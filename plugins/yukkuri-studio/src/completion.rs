use crate::delivery::script_video_type;
use crate::model::{artifact_name, project_artifacts};
use crate::path_migrations::migrated_path;
use crate::source::short_source;
use crate::stat_ino;
use crate::{
    Result, StudioError, is_within_dir, now_ms, relative_path, resolve_path, stat_identity,
    stat_mtime_ms,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Clone)]
struct CachedText {
    key: String,
    text: String,
}

#[derive(Clone)]
struct RootCache {
    key: String,
    at_ms: i64,
    values: HashMap<String, Value>,
    contents: HashMap<PathBuf, CachedText>,
    order: u64,
}

static CACHES: OnceLock<Mutex<(u64, HashMap<PathBuf, RootCache>)>> = OnceLock::new();

fn caches() -> &'static Mutex<(u64, HashMap<PathBuf, RootCache>)> {
    CACHES.get_or_init(|| Mutex::new((0, HashMap::new())))
}

pub fn invalidate_completion(root: &Path) {
    caches().lock().unwrap().1.remove(root);
}

fn with_completion(project: &Value, completion: Option<&Value>) -> Value {
    let mut out = project.clone();
    if let Some(obj) = out.as_object_mut() {
        if obj.get("videoType").is_none() || obj.get("videoType") == Some(&Value::Null) {
            if let Some(vt) = completion
                .and_then(|c| c.get("videoType"))
                .filter(|v| !v.is_null())
            {
                obj.insert("videoType".to_owned(), vt.clone());
            }
        }
        if let Some(sv) = completion
            .and_then(|c| c.get("sourceVideo"))
            .filter(|v| !v.is_null())
        {
            obj.insert("sourceVideo".to_owned(), sv.clone());
        } else {
            obj.remove("sourceVideo");
        }
        if let Some(c) = completion {
            obj.insert("completion".to_owned(), c.clone());
        } else {
            obj.remove("completion");
        }
    }
    out
}

struct VideoEntry {
    path: PathBuf,
    st: Metadata,
}

struct ReceiptEntry {
    path: PathBuf,
    st: Metadata,
    r: Value,
    deleted: bool,
}

fn is_valid_video_id(s: &str) -> bool {
    s.len() == 11
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn receipt_matches(base: &Path, receipt: &ReceiptEntry, video: &VideoEntry) -> bool {
    let v_str = video.path.to_string_lossy();
    let stem = v_str
        .strip_suffix(".webm")
        .or_else(|| v_str.strip_suffix(".mp4"))
        .unwrap_or(&v_str);
    let same_stem = receipt.path.to_string_lossy() == format!("{stem}.youtube.json");
    let mut same_file = same_stem;

    let obj = match receipt.r.as_object() {
        Some(o) => o,
        None => return false,
    };

    if let Some(file_val) = obj.get("file") {
        let Some(file) = file_val.as_str() else {
            return false;
        };
        if file.is_empty() || file.len() > 4096 || file.contains('\0') {
            return false;
        }
        let Ok(migrated) = migrated_path(base, file) else {
            return false;
        };
        let Ok(target) = fs::canonicalize(resolve_path(base, &migrated)) else {
            return false;
        };
        let Ok(video_real) = fs::canonicalize(&video.path) else {
            return false;
        };
        same_file = is_within_dir(base, &target) && target == video_real;
    } else if !same_stem {
        return false;
    }

    if !same_file {
        return false;
    }

    let expected_size = video.st.len() as i64;
    let expected_mtime = stat_mtime_ms(&video.st) / 1000;

    for (key, expected) in [("size", expected_size), ("mtime", expected_mtime)] {
        match obj.get(key) {
            None => {
                if !same_stem {
                    return false;
                }
            }
            Some(v) => {
                let actual = v.as_i64().or_else(|| v.as_f64().map(|f| f as i64));
                if actual != Some(expected) {
                    return false;
                }
            }
        }
    }
    true
}

fn list_media_files(
    base: &Path,
    dir: &Path,
    dir_cache: &mut HashMap<PathBuf, Vec<PathBuf>>,
) -> Result<Vec<PathBuf>> {
    if let Some(existing) = dir_cache.get(dir) {
        return Ok(existing.clone());
    }
    let actual = match fs::canonicalize(dir) {
        Ok(p) => p,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            dir_cache.insert(dir.to_path_buf(), Vec::new());
            return Ok(Vec::new());
        }
        Err(e) => return Err(e.into()),
    };
    if actual != base && !is_within_dir(base, &actual) {
        return Err(StudioError::new("範囲外"));
    }
    let mut out = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.ends_with(".webm")
            || name_str.ends_with(".mp4")
            || name_str.ends_with(".youtube.json")
            || name_str.ends_with(".youtube.deleted.json")
        {
            out.push(entry.path());
        }
    }
    dir_cache.insert(dir.to_path_buf(), out.clone());
    Ok(out)
}

pub fn completion_state(root: &Path, state: &Value) -> Result<Value> {
    let projects = state
        .get("projects")
        .and_then(Value::as_array)
        .ok_or_else(|| StudioError::new("制作台帳の形式が不正です"))?;

    let key_vec: Vec<Value> = projects
        .iter()
        .map(|p| {
            json!([
                p.get("id"),
                p.get("workDir"),
                p.get("artifactPrefix"),
                p.get("artifactFiles"),
                p.get("videoType"),
                p.get("title"),
                p.get("htmlReview")
            ])
        })
        .collect();
    let key = serde_json::to_string(&key_vec)?;

    let prior_cache = {
        let guard = caches().lock().unwrap();
        guard.1.get(root).cloned()
    };

    if let Some(ref cached) = prior_cache
        && cached.key == key
        && now_ms() - cached.at_ms < 10_000
    {
        let mut next_state = state.clone();
        let next_projects: Vec<Value> = projects
            .iter()
            .map(|p| {
                let id = p.get("id").and_then(Value::as_str).unwrap_or("");
                with_completion(p, cached.values.get(id))
            })
            .collect();
        next_state
            .as_object_mut()
            .unwrap()
            .insert("projects".to_owned(), Value::Array(next_projects));
        return Ok(next_state);
    }

    let mut contents: HashMap<PathBuf, CachedText> = HashMap::new();
    let read_text = |path: &Path,
                     st: &Metadata,
                     contents: &mut HashMap<PathBuf, CachedText>|
     -> Result<String> {
        let id_key = stat_identity(st);
        if let Some(prior) = prior_cache.as_ref().and_then(|c| c.contents.get(path))
            && prior.key == id_key
        {
            contents.insert(path.to_path_buf(), prior.clone());
            return Ok(prior.text.clone());
        }
        let value = fs::read_to_string(path)?;
        let after = fs::symlink_metadata(path)?;
        if stat_identity(&after) != id_key {
            return Err(StudioError::new("成果物が更新中です"));
        }
        contents.insert(
            path.to_path_buf(),
            CachedText {
                key: id_key,
                text: value.clone(),
            },
        );
        Ok(value)
    };

    let base = fs::canonicalize(root)?;
    let mut dir_cache: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
    let mut shared = list_media_files(&base, &base.join("output"), &mut dir_cache)?;
    shared.extend(list_media_files(
        &base,
        &base.join("output/webm"),
        &mut dir_cache,
    )?);

    let mut prefix_counts: HashMap<String, usize> = HashMap::new();
    for p in projects {
        if let Ok(sname) = artifact_name(p, "script")
            && let Some(prefix) = sname.strip_suffix(".txt")
        {
            *prefix_counts.entry(prefix.to_owned()).or_insert(0) += 1;
        }
    }

    let mut values: HashMap<String, Value> = HashMap::new();
    for p in projects {
        let id = p.get("id").and_then(Value::as_str).unwrap_or("");
        let computed = (|| -> Result<Value> {
            let paths = project_artifacts(&base, id, p)?;
            let work = paths.dir.clone();
            let sname = artifact_name(p, "script")?;
            let prefix = sname.strip_suffix(".txt").unwrap_or(&sname);
            let mut candidates = list_media_files(&base, &work, &mut dir_cache)?;
            if prefix_counts.get(prefix).copied() == Some(1) {
                candidates.extend(shared.iter().cloned());
            }
            let prefix_dot = format!("{prefix}.");
            candidates.retain(|f| {
                f.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(&prefix_dot))
            });

            let mut videos: Vec<VideoEntry> = Vec::new();
            let mut receipts: Vec<ReceiptEntry> = Vec::new();
            let mut invalid = false;

            for path in candidates {
                let Ok(st) = fs::symlink_metadata(&path) else {
                    continue;
                };
                if !st.is_file() {
                    continue;
                }
                let p_str = path.to_string_lossy();
                if p_str.ends_with(".webm") || p_str.ends_with(".mp4") {
                    if st.len() > 0 {
                        videos.push(VideoEntry { path, st });
                    }
                    continue;
                }
                if st.len() > 1_048_576 {
                    invalid = true;
                    continue;
                }
                match read_text(&path, &st, &mut contents)
                    .and_then(|t| serde_json::from_str::<Value>(&t).map_err(Into::into))
                {
                    Ok(r)
                        if r.get("videoId")
                            .and_then(Value::as_str)
                            .is_some_and(is_valid_video_id) =>
                    {
                        let deleted = p_str.ends_with(".youtube.deleted.json");
                        receipts.push(ReceiptEntry {
                            path,
                            st,
                            r,
                            deleted,
                        });
                    }
                    _ => invalid = true,
                }
            }

            videos.sort_by_key(|v| std::cmp::Reverse(stat_mtime_ms(&v.st)));
            receipts.sort_by_key(|r| std::cmp::Reverse(stat_mtime_ms(&r.st)));

            let video = videos.first();
            let receipt = receipts.first();

            let mut has_html = false;
            let mut html_review_current = false;
            if let Ok(movie_path) = paths.path("movie")
                && let Ok(st) = fs::symlink_metadata(&movie_path)
            {
                has_html = true;
                if let Some(saved) = p.get("htmlReview").and_then(|h| h.get("artifact")) {
                    let rel = relative_path(&base, &movie_path)
                        .to_string_lossy()
                        .into_owned();
                    html_review_current = saved.get("file").and_then(Value::as_str) == Some(&rel)
                        && saved.get("size").and_then(Value::as_u64) == Some(st.len())
                        && saved.get("mtimeMs").and_then(Value::as_i64) == Some(stat_mtime_ms(&st))
                        && saved.get("ino").and_then(Value::as_u64) == Some(stat_ino(&st));
                }
            }
            let html_review_status = if let Some(hr) = p.get("htmlReview").filter(|v| !v.is_null())
            {
                if html_review_current {
                    hr.get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("pending")
                } else {
                    "stale"
                }
            } else {
                "pending"
            };

            let mut script_text: Option<String> = None;
            let script_path = work.join(&sname);
            if let Ok(st) = fs::symlink_metadata(&script_path)
                && st.is_file()
                && st.len() <= 1_048_576
                && let Ok(actual) = fs::canonicalize(&script_path)
                && is_within_dir(&base, &actual)
                && let Ok(t) = read_text(&script_path, &st, &mut contents)
            {
                script_text = Some(t);
            }

            let inferred_vt =
                if p.get("videoType").is_none() || p.get("videoType") == Some(&Value::Null) {
                    script_video_type(script_text.as_deref().unwrap_or(""))
                } else {
                    None
                };

            let mut proj_for_source = p.clone();
            if let Some(ref vt) = inferred_vt {
                proj_for_source
                    .as_object_mut()
                    .unwrap()
                    .insert("videoType".to_owned(), Value::String(vt.clone()));
            }
            let source_video = short_source(
                &base,
                &work,
                &proj_for_source,
                projects,
                script_text.as_deref(),
            );

            let mut upload = match receipt {
                Some(r) if r.deleted => "deleted",
                Some(_) => "uploaded",
                None if invalid => "attention",
                None => "missing",
            };
            if let (Some(r), Some(v)) = (receipt, video)
                && !r.deleted
                && !receipt_matches(&base, r, v)
            {
                upload = "stale";
            }

            let url = receipt
                .filter(|r| !r.deleted)
                .and_then(|r| r.r.get("videoId").and_then(Value::as_str))
                .map(|vid| format!("https://youtu.be/{vid}"))
                .unwrap_or_default();

            let mut obj = json!({
                "hasHtml": has_html,
                "htmlReviewCurrent": html_review_current,
                "htmlReviewStatus": html_review_status,
                "video": if video.is_some() { "created" } else { "missing" },
                "format": if video.is_some_and(|v| v.path.to_string_lossy().ends_with(".mp4")) { "MP4" } else { "WebM" },
                "file": video.map(|v| relative_path(&base, &v.path).to_string_lossy().into_owned()).unwrap_or_default(),
                "upload": upload,
                "url": url,
                "receipt": receipt.map(|r| relative_path(&base, &r.path).to_string_lossy().into_owned()).unwrap_or_default(),
            });
            if let Some(vt) = inferred_vt {
                obj.as_object_mut()
                    .unwrap()
                    .insert("videoType".to_owned(), Value::String(vt));
            }
            if let Some(sv) = source_video {
                obj.as_object_mut()
                    .unwrap()
                    .insert("sourceVideo".to_owned(), sv);
            }
            Ok(obj)
        })();

        values.insert(
            id.to_owned(),
            computed.unwrap_or_else(|_| json!({ "video": "attention", "upload": "attention" })),
        );
    }

    let url_by_id: HashMap<String, String> = values
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                v.get("url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
            )
        })
        .collect();
    for val in values.values_mut() {
        if let Some(source) = val.get_mut("sourceVideo").and_then(Value::as_object_mut)
            && let Some(pid) = source.get("projectId").and_then(Value::as_str)
        {
            let linked_url = url_by_id.get(pid).cloned().unwrap_or_default();
            source.insert("url".to_owned(), Value::String(linked_url));
        }
    }

    {
        let mut guard = caches().lock().unwrap();
        guard.0 += 1;
        let order = guard.0;
        guard.1.insert(
            root.to_path_buf(),
            RootCache {
                key,
                at_ms: now_ms(),
                values: values.clone(),
                contents,
                order,
            },
        );
        if guard.1.len() > 8
            && let Some(oldest) = guard
                .1
                .iter()
                .min_by_key(|(_, v)| v.order)
                .map(|(k, _)| k.clone())
        {
            guard.1.remove(&oldest);
        }
    }

    let mut next_state = state.clone();
    let next_projects: Vec<Value> = projects
        .iter()
        .map(|p| {
            let id = p.get("id").and_then(Value::as_str).unwrap_or("");
            with_completion(p, values.get(id))
        })
        .collect();
    next_state
        .as_object_mut()
        .unwrap()
        .insert("projects".to_owned(), Value::Array(next_projects));
    Ok(next_state)
}

pub fn completion_labels(p: &Value) -> (String, &'static str) {
    let c = p.get("completion");
    let format = c
        .and_then(|c| c.get("format"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("動画");
    let video = match c.and_then(|c| c.get("video")).and_then(Value::as_str) {
        Some("created") => format!("{format}作成済"),
        Some("missing") => "未作成".to_owned(),
        Some("attention") => "要確認".to_owned(),
        _ => "未確認".to_owned(),
    };
    let upload = match c.and_then(|c| c.get("upload")).and_then(Value::as_str) {
        Some("uploaded") => "アップロード済",
        Some("stale") => "再投稿待ち",
        Some("deleted") => "削除記録あり",
        Some("missing") => "記録なし",
        Some("attention") => "記録要確認",
        _ => "未確認",
    };
    (video, upload)
}
