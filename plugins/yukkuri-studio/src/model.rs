use crate::delivery::delivery_options;
use crate::path_migrations::migrated_path;
use crate::playlist_routing::{apply_playlist_routing, read_playlist_routing};
use crate::series::is_mv;
use crate::{
    Result, StudioError, is_uuid_lower, is_within_dir, now_iso, pid_alive, relative_path,
    resolve_path, write_atomic, write_new_file_0600,
};
use serde_json::{Map, Value, json};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

pub const STAGES: &[&str] = &[
    "brief", "research", "outline", "script", "readings", "voice", "render", "qa", "publish",
];
pub const STAGE_NAMES: &[&str] = &[
    "企画",
    "調査・出典",
    "構成",
    "台本",
    "読みの確認",
    "音声",
    "動画",
    "品質確認",
    "公開準備",
];
pub const STATUSES: &[&str] = &["pending", "working", "review", "done", "failed"];

pub const ARTIFACTS: &[(&str, &str)] = &[
    ("brief", "order.json"),
    ("facts", "video.facts.md"),
    ("outline", "video.outline.md"),
    ("script", "video.txt"),
    ("movie", "video.html"),
    ("timeline", "video.info.json"),
    ("qa", "video.qa.md"),
    ("description", "video.description.txt"),
    ("thumbnail", "video.thumbnail.png"),
];

pub const LIBRARY: &str = ".yukkuri-studio/library.json";
pub const DEFAULT_CONCURRENT_VIDEOS: u64 = 2;
pub const MAX_CONCURRENT_VIDEOS: u64 = 8;
pub const MAX_LIBRARY_BYTES: usize = 1024 * 1024;

pub fn artifact_template(kind: &str) -> Option<&'static str> {
    ARTIFACTS.iter().find(|(k, _)| *k == kind).map(|(_, v)| *v)
}

pub fn concurrency_limit(value: Option<&Value>) -> Result<u64> {
    let err = || StudioError::new("動画制作の並列数は1〜8の整数を指定してください");
    let n = match value {
        None | Some(Value::Null) => DEFAULT_CONCURRENT_VIDEOS,
        Some(Value::Number(num)) => num.as_u64().ok_or_else(err)?,
        Some(Value::String(s)) => {
            if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
                return Err(err());
            }
            s.parse::<u64>().map_err(|_| err())?
        }
        _ => return Err(err()),
    };
    if !(1..=MAX_CONCURRENT_VIDEOS).contains(&n) {
        return Err(err());
    }
    Ok(n)
}

pub fn preview_size_limit(value: Option<&Value>) -> Result<u64> {
    let err = || StudioError::new("成果物の確認サイズは0以上の整数MiBを指定してください");
    let n = match value {
        None | Some(Value::Null) => 64,
        Some(Value::Number(num)) => num.as_u64().ok_or_else(err)?,
        Some(Value::String(s)) => {
            if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
                return Err(err());
            }
            s.parse::<u64>().map_err(|_| err())?
        }
        _ => return Err(err()),
    };
    const MAX_SAFE_MIB: u64 = 9_007_199_254_740_991 / (1024 * 1024);
    if n > MAX_SAFE_MIB {
        return Err(StudioError::new("成果物の確認サイズが大きすぎます"));
    }
    Ok(n)
}

pub fn load(root: &Path) -> Result<Value> {
    let path = root.join(LIBRARY);
    let stat = fs::symlink_metadata(&path)?;
    if !stat.is_file() || stat.len() > MAX_LIBRARY_BYTES as u64 {
        return Err(StudioError::new(
            "制作台帳が大きすぎるか、通常のファイルではありません",
        ));
    }
    let text = fs::read_to_string(&path)?;
    let mut state: Value = serde_json::from_str(&text)?;
    let valid = state.get("version").and_then(Value::as_u64) == Some(1)
        && state
            .get("projects")
            .and_then(Value::as_array)
            .is_some_and(|a| a.len() <= 500)
        && state.get("skillDir").is_some_and(Value::is_string);
    if !valid {
        return Err(StudioError::new("制作台帳の形式が不正です"));
    }
    let conc = concurrency_limit(state.get("maxConcurrentVideos"))?;
    let limit = preview_size_limit(state.get("previewLimitMiB"))?;
    if let Some(obj) = state.as_object_mut() {
        obj.insert("maxConcurrentVideos".to_owned(), json!(conc));
        obj.insert("previewLimitMiB".to_owned(), json!(limit));
    }
    Ok(state)
}

pub fn save(root: &Path, state: &Value) -> Result<()> {
    let path = root.join(LIBRARY);
    fs::create_dir_all(root.join(".yukkuri-studio"))?;
    let mut text = format!("{}\n", serde_json::to_string_pretty(state)?);
    if text.len() > MAX_LIBRARY_BYTES {
        text = format!("{}\n", serde_json::to_string(state)?);
    }
    if text.len() > MAX_LIBRARY_BYTES {
        return Err(StudioError::new(
            "制作台帳の1MiB上限を超えています。制作室を別のワークスペースへ分けてください",
        ));
    }
    write_atomic(&path, text.as_bytes())
}

pub fn update<T, F>(root: &Path, f: F) -> Result<T>
where
    F: FnOnce(&mut Value) -> Result<T>,
{
    let lock_path = root.join(".yukkuri-studio/update.lock");
    let reclaim_path = root.join(".yukkuri-studio/update.lock.reclaim");
    let mut acquired = false;
    for _ in 0..100 {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&lock_path)
        {
            Ok(mut file) => {
                let _ = file.write_all(json!({"pid": std::process::id()}).to_string().as_bytes());
                acquired = true;
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if let Ok(_reclaim) = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&reclaim_path)
                {
                    if let Ok(raw) = fs::read_to_string(&lock_path)
                        && let Ok(owner) = serde_json::from_str::<Value>(&raw)
                        && let Some(pid) = owner.get("pid").and_then(Value::as_i64)
                        && pid > 0
                        && !pid_alive(pid as i32)
                    {
                        let _ = fs::remove_file(&lock_path);
                    }
                    let _ = fs::remove_file(&reclaim_path);
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(e.into()),
        }
    }
    if !acquired {
        return Err(StudioError::new(
            "台帳の更新中です。少し待って再試行してください",
        ));
    }
    let result = (|| -> Result<T> {
        let mut state = load(root)?;
        let out = f(&mut state)?;
        save(root, &state)?;
        Ok(out)
    })();
    let _ = fs::remove_file(&lock_path);
    result
}

pub fn project_of<'a>(state: &'a Value, id: &str) -> Result<&'a Value> {
    state
        .get("projects")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .find(|p| p.get("id").and_then(Value::as_str) == Some(id))
        })
        .ok_or_else(|| StudioError::new("制作が見つかりません"))
}

pub fn project_of_mut<'a>(state: &'a mut Value, id: &str) -> Result<&'a mut Value> {
    state
        .get_mut("projects")
        .and_then(Value::as_array_mut)
        .and_then(|arr| {
            arr.iter_mut()
                .find(|p| p.get("id").and_then(Value::as_str) == Some(id))
        })
        .ok_or_else(|| StudioError::new("制作が見つかりません"))
}

pub fn metadata_dir(root: &Path, id: &str) -> Result<PathBuf> {
    if !is_uuid_lower(id) {
        return Err(StudioError::new("制作IDが不正です"));
    }
    folder_within(root, &format!(".yukkuri-studio/projects/{id}"), false)
}

pub fn folder_within(root: &Path, input: &str, create: bool) -> Result<PathBuf> {
    if input.trim().is_empty() || input.contains('\0') {
        return Err(StudioError::new("制作フォルダを指定してください"));
    }
    let migrated = migrated_path(root, input)?;
    let base = fs::canonicalize(root)?;
    let target = resolve_path(&base, &migrated);
    let rel = relative_path(&base, &target);
    let rel_str = rel.to_string_lossy();
    if rel_str == ".." || rel_str.starts_with("../") || rel.is_absolute() {
        return Err(StudioError::new("制作フォルダはPJ内を指定してください"));
    }
    let mut cursor = base.clone();
    for part in rel.components() {
        let s = part.as_os_str();
        if s.is_empty() || s == "." {
            continue;
        }
        cursor.push(s);
        match fs::symlink_metadata(&cursor) {
            Ok(st) => {
                let actual = fs::canonicalize(&cursor)?;
                if actual != base && !is_within_dir(&base, &actual) {
                    return Err(StudioError::new("制作フォルダが範囲外です"));
                }
                if !st.is_dir() {
                    return Err(StudioError::new(
                        "制作フォルダは通常のディレクトリを指定してください",
                    ));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if !create {
                    return Err(e.into());
                }
                fs::create_dir(&cursor)?;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(fs::canonicalize(&target)?)
}

pub fn project_dir(root: &Path, id: &str, snapshot: Option<&Value>) -> Result<PathBuf> {
    let loaded;
    let project = match snapshot {
        Some(p) => p,
        None => {
            loaded = load(root)?;
            project_of(&loaded, id)?
        }
    };
    if let Some(work_dir) = project
        .get("workDir")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        folder_within(root, work_dir, false)
    } else {
        metadata_dir(root, id)
    }
}

fn valid_prefix(prefix: &str) -> bool {
    !prefix.trim().is_empty()
        && prefix.chars().count() <= 120
        && prefix != "."
        && prefix != ".."
        && !prefix
            .chars()
            .any(|c| c == '/' || c == '\\' || (c as u32) <= 0x1f)
}

pub fn set_project_folder(
    root: &Path,
    project: &mut Value,
    input: &str,
    prefix: &str,
) -> Result<()> {
    if project
        .get("job")
        .and_then(|j| j.get("status"))
        .and_then(Value::as_str)
        == Some("working")
    {
        return Err(StudioError::new(
            "ジョブ実行中は制作フォルダを変更できません",
        ));
    }
    if !valid_prefix(prefix) {
        return Err(StudioError::new(
            "成果物の名前には拡張子を含めず、ファイル名だけを指定してください",
        ));
    }
    let base = fs::canonicalize(root)?;
    let dir = folder_within(&base, input, false)?;
    let rel = relative_path(&base, &dir);
    let rel_str = rel.to_string_lossy();
    let work_dir = if rel_str.is_empty() {
        ".".to_owned()
    } else {
        rel_str.into_owned()
    };
    if let Some(obj) = project.as_object_mut() {
        obj.remove("artifactFiles");
        obj.insert("workDir".to_owned(), Value::String(work_dir));
        obj.insert(
            "artifactPrefix".to_owned(),
            Value::String(prefix.to_owned()),
        );
        obj.insert("updatedAt".to_owned(), Value::String(now_iso()));
    }
    Ok(())
}

pub fn artifact_name(project: &Value, kind: &str) -> Result<String> {
    let tmpl = artifact_template(kind).ok_or_else(|| StudioError::new("成果物の種類が不正です"))?;
    let prefix = project
        .get("artifactPrefix")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("video");
    if !valid_prefix(prefix) {
        return Err(StudioError::new("成果物の名前が不正です"));
    }
    if kind == "brief" {
        Ok(tmpl.to_owned())
    } else if let Some(rest) = tmpl.strip_prefix("video") {
        Ok(format!("{prefix}{rest}"))
    } else {
        Ok(tmpl.to_owned())
    }
}

pub fn artifact_in_dir(root: &Path, project: &Value, kind: &str, dir: &Path) -> Result<PathBuf> {
    let mut path = dir.join(artifact_name(project, kind)?);
    let custom_movie = project
        .get("artifactFiles")
        .and_then(|f| f.get("movie"))
        .and_then(Value::as_str);

    if kind == "movie" && is_mv(project) && custom_movie.is_none() {
        match fs::symlink_metadata(&path) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                path = dir.join("index.html");
            }
            Err(e) => return Err(e.into()),
        }
    }

    let mut fallback = false;
    if kind == "movie"
        && let Some(_) = custom_movie
    {
        if is_mv(project) {
            fallback = true;
        } else {
            match fs::symlink_metadata(&path) {
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => fallback = true,
                Err(e) => return Err(e.into()),
            }
        }
    }

    if fallback {
        let movie_rel = custom_movie.unwrap();
        let base = fs::canonicalize(root)?;
        let candidate = resolve_path(&base, movie_rel);
        if !is_within_dir(&base, &candidate) {
            return Err(StudioError::new("成果物が範囲外です"));
        }
        let actual = fs::canonicalize(&candidate)?;
        if !is_within_dir(&base, &actual) {
            return Err(StudioError::new("成果物が範囲外です"));
        }
        let stat = fs::symlink_metadata(&candidate)?;
        if !stat.is_file() {
            return Err(StudioError::new(
                "成果物が範囲外か、通常のファイルではありません",
            ));
        }
        return Ok(candidate);
    }

    let stat = fs::symlink_metadata(&path)?;
    let actual = fs::canonicalize(&path)?;
    if !stat.is_file() || !is_within_dir(dir, &actual) {
        return Err(StudioError::new(
            "成果物が範囲外か、通常のファイルではありません",
        ));
    }
    Ok(path)
}

pub fn artifact_path(
    root: &Path,
    id: &str,
    kind: &str,
    snapshot: Option<&Value>,
) -> Result<PathBuf> {
    if artifact_template(kind).is_none() {
        return Err(StudioError::new("成果物の種類が不正です"));
    }
    let loaded;
    let project = match snapshot {
        Some(p) => p,
        None => {
            loaded = load(root)?;
            project_of(&loaded, id)?
        }
    };
    let dir = if kind == "brief" {
        metadata_dir(root, id)?
    } else {
        project_dir(root, id, Some(project))?
    };
    artifact_in_dir(root, project, kind, &dir)
}

pub struct ProjectArtifacts<'a> {
    root: &'a Path,
    id: &'a str,
    project: &'a Value,
    pub dir: PathBuf,
}

impl<'a> ProjectArtifacts<'a> {
    pub fn path(&self, kind: &str) -> Result<PathBuf> {
        if artifact_template(kind).is_none() {
            return Err(StudioError::new("成果物の種類が不正です"));
        }
        if kind == "brief" {
            let mdir = metadata_dir(self.root, self.id)?;
            artifact_in_dir(self.root, self.project, kind, &mdir)
        } else {
            artifact_in_dir(self.root, self.project, kind, &self.dir)
        }
    }
}

pub fn project_artifacts<'a>(
    root: &'a Path,
    id: &'a str,
    project: &'a Value,
) -> Result<ProjectArtifacts<'a>> {
    let dir = project_dir(root, id, Some(project))?;
    Ok(ProjectArtifacts {
        root,
        id,
        project,
        dir,
    })
}

pub fn video_folder_name(title: &str, video_name: &str) -> Result<String> {
    let mut name = video_name.trim().to_owned();
    if name.is_empty() {
        let text: String = title.nfkc().collect::<String>().trim().to_owned();
        if text.bytes().any(|b| !(0x20..=0x7e).contains(&b)) {
            return Err(StudioError::new(
                "制作フォルダを自動作成するには動画名（ローマ字）を指定してください",
            ));
        }
        let lower = text.to_lowercase();
        let mut slug = String::new();
        let mut prev_dash = false;
        for ch in lower.chars() {
            if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
                slug.push(ch);
                prev_dash = false;
            } else if !prev_dash && !slug.is_empty() {
                slug.push('-');
                prev_dash = true;
            }
        }
        name = slug.trim_matches('-').to_owned();
    }
    let valid_chars = !name.is_empty()
        && name.len() <= 100
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--")
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && name.bytes().any(|b| b.is_ascii_lowercase())
        && !is_uuid_lower(&name);
    if !valid_chars {
        return Err(StudioError::new(
            "動画名には半角英小文字・数字・ハイフンを使い、動画の内容が分かるローマ字名を指定してください",
        ));
    }
    Ok(name)
}

pub fn series_folder(series: &str) -> Result<&'static str> {
    match series {
        "10sen" => Ok("10sen"),
        "kaisetsu" => Ok("kaisetsu"),
        "tabi" => Ok("tabi"),
        "ranking" | "top10" => Ok("top10"),
        "konto" => Ok("konto"),
        "mv" => Ok("mv"),
        _ => Err(StudioError::new(
            "シリーズは10sen・kaisetsu・tabi・ranking（top10）・konto・mvから選んでください",
        )),
    }
}

fn new_video_folder(root: &Path, name: &str, series: &str, video_type: &str) -> Result<PathBuf> {
    let sf = series_folder(series)?;
    let rel = if video_type == "short" {
        format!("videos/{sf}/short")
    } else {
        format!("videos/{sf}")
    };
    let parent = folder_within(root, &rel, true)?;
    for i in 1..=500 {
        let candidate = if i == 1 {
            parent.join(name)
        } else {
            parent.join(format!("{name}-{i}"))
        };
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(StudioError::new(
        "同名の制作フォルダが多すぎます。別の動画名を指定してください",
    ))
}

#[allow(clippy::too_many_arguments)]
pub fn create_project(
    root: &Path,
    state: &mut Value,
    title: &str,
    theme: &str,
    work_dir: &str,
    prefix: &str,
    video_name: &str,
    series: &str,
    delivery: Option<&Value>,
) -> Result<Value> {
    if title.trim().is_empty() || title.chars().count() > 120 || theme.chars().count() > 2000 {
        return Err(StudioError::new("題・テーマを確認してください"));
    }
    let count = state
        .get("projects")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    if count >= 500 {
        return Err(StudioError::new("制作は500件までです"));
    }
    let settings = delivery_options(delivery, None)?;
    let routing = read_playlist_routing(root)?;
    let folder_name = if work_dir.is_empty() {
        Some(video_folder_name(title, video_name)?)
    } else {
        None
    };
    if !valid_prefix(prefix) {
        return Err(StudioError::new(
            "成果物の名前には拡張子を含めず、ファイル名だけを指定してください",
        ));
    }
    let work = if !work_dir.is_empty() {
        folder_within(root, work_dir, false)?
    } else {
        new_video_folder(
            root,
            folder_name.as_deref().unwrap(),
            series,
            &settings.video_type,
        )?
    };
    let id = Uuid::new_v4().to_string();
    let dir = folder_within(root, &format!(".yukkuri-studio/projects/{id}"), true)?;
    let order = json!({
        "title": title,
        "theme": theme,
        "videoType": settings.video_type,
        "publication": settings.publication,
    });
    write_new_file_0600(
        &dir.join("order.json"),
        format!("{}\n", serde_json::to_string_pretty(&order)?).as_bytes(),
    )?;

    let mut stage_map = Map::new();
    for s in STAGES {
        stage_map.insert((*s).to_owned(), json!({ "status": "pending", "note": "" }));
    }
    let mut project = json!({
        "id": id,
        "title": title.trim(),
        "theme": theme,
        "updatedAt": now_iso(),
        "stages": stage_map,
        "review": { "status": "pending", "note": "" },
        "job": Value::Null,
        "videoType": settings.video_type,
        "publication": settings.publication,
        "deliveryExplicit": delivery.is_some(),
    });
    set_project_folder(root, &mut project, &work.to_string_lossy(), prefix)?;
    if work_dir.is_empty() || series == "mv" {
        project
            .as_object_mut()
            .unwrap()
            .insert("series".to_owned(), Value::String(series.to_owned()));
    }
    apply_playlist_routing(&mut project, routing.as_ref());
    state
        .get_mut("projects")
        .and_then(Value::as_array_mut)
        .unwrap()
        .insert(0, project.clone());
    Ok(project)
}

pub fn set_review(project: &mut Value, status: &str, note: &str) -> Result<()> {
    if !matches!(status, "pending" | "approved" | "changes") || note.chars().count() > 2000 {
        return Err(StudioError::new("レビューの値が不正です"));
    }
    if let Some(obj) = project.as_object_mut() {
        obj.insert(
            "review".to_owned(),
            json!({ "status": status, "note": note }),
        );
        obj.insert("updatedAt".to_owned(), Value::String(now_iso()));
    }
    Ok(())
}

pub fn set_stage(project: &mut Value, stage: &str, status: &str, note: &str) -> Result<()> {
    if !STAGES.contains(&stage) || !STATUSES.contains(&status) || note.chars().count() > 2000 {
        return Err(StudioError::new("工程・状態・メモが不正です"));
    }
    if let Some(stages_obj) = project.get_mut("stages").and_then(Value::as_object_mut) {
        stages_obj.insert(stage.to_owned(), json!({ "status": status, "note": note }));
    }
    if let Some(obj) = project.as_object_mut() {
        obj.insert("updatedAt".to_owned(), Value::String(now_iso()));
    }
    Ok(())
}

pub fn init(root: &Path, skill_dir: Option<&str>) -> Result<PathBuf> {
    let resolved = fs::canonicalize(root)?;
    match fs::symlink_metadata(resolved.join(LIBRARY)) {
        Ok(_) => return Err(StudioError::new("すでに初期化されています")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let skill = match skill_dir.filter(|s| !s.is_empty()) {
        Some(sd) => fs::canonicalize(sd)?.to_string_lossy().into_owned(),
        None => String::new(),
    };
    save(
        &resolved,
        &json!({
            "version": 1,
            "maxConcurrentVideos": DEFAULT_CONCURRENT_VIDEOS,
            "previewLimitMiB": 64,
            "skillDir": skill,
            "projects": []
        }),
    )?;
    Ok(resolved)
}
