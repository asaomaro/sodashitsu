use crate::model::artifact_path;
use crate::{
    Result, StudioError, is_within_dir, parse_iso_ms, relative_path, resolve_path, sha256_hex,
    stat_identity,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub const AUDIT_DIRECTORY: &str = "docs/runs/2026-10-23-preset-audit";

const GROUPS: &[(&str, &str)] = &[
    ("confirmed_issues", "問題確認"),
    ("followup_differences", "標準との差・要確認"),
    ("historical_rule_differences", "旧ルールとの差"),
    ("excluded_exceptions", "個別指示・実装による例外"),
];

fn sha_ok(x: Option<&str>) -> bool {
    x.is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn text_ok(x: Option<&str>) -> bool {
    x.is_some_and(|s| s.chars().count() <= 10_000)
}

#[derive(Clone)]
struct CacheEntry<T> {
    key: String,
    value: T,
    order: u64,
}

static JSON_CACHE: OnceLock<Mutex<(u64, HashMap<PathBuf, CacheEntry<Value>>)>> = OnceLock::new();
static HASH_CACHE: OnceLock<Mutex<(u64, HashMap<PathBuf, CacheEntry<String>>)>> = OnceLock::new();

fn remember<T: Clone>(
    map: &Mutex<(u64, HashMap<PathBuf, CacheEntry<T>>)>,
    path: PathBuf,
    key: String,
    value: T,
) {
    let mut guard = map.lock().unwrap();
    guard.0 += 1;
    let order = guard.0;
    if guard.1.len() >= 32
        && let Some(oldest) = guard
            .1
            .iter()
            .min_by_key(|(_, v)| v.order)
            .map(|(k, _)| k.clone())
    {
        guard.1.remove(&oldest);
    }
    guard.1.insert(path, CacheEntry { key, value, order });
}

pub fn audit_file(root: &Path, input: &str) -> Result<PathBuf> {
    if !text_ok(Some(input)) || input.is_empty() || input.contains('\0') {
        return Err(StudioError::new("根拠ファイルのパスが不正です"));
    }
    let base = fs::canonicalize(root)?;
    let path = fs::canonicalize(resolve_path(&base, input))?;
    let rel = relative_path(&base, &path);
    let rel_str = rel.to_string_lossy();
    if rel_str.is_empty()
        || rel_str == ".."
        || rel_str.starts_with("../")
        || resolve_path(&base, &rel_str) != path
    {
        return Err(StudioError::new("根拠ファイルはPJ内に限ります"));
    }
    let st = fs::metadata(&path)?;
    if !st.is_file() {
        return Err(StudioError::new("根拠は通常のファイルに限ります"));
    }
    Ok(path)
}

pub fn read_audit_json(root: &Path, input: &str) -> Result<Value> {
    let path = audit_file(root, input)?;
    let st = fs::metadata(&path)?;
    let key = stat_identity(&st);
    if st.len() > 4 * 1024 * 1024 {
        return Err(StudioError::new("監査JSONが4MiB上限を超えています"));
    }
    let cache = JSON_CACHE.get_or_init(|| Mutex::new((0, HashMap::new())));
    if let Some(entry) = cache.lock().unwrap().1.get(&path)
        && entry.key == key
    {
        return Ok(entry.value.clone());
    }
    let mut file = File::open(&path)?;
    if stat_identity(&file.metadata()?) != key {
        return Err(StudioError::new("監査データの更新中です"));
    }
    let mut bytes = Vec::with_capacity(st.len() as usize + 1);
    file.read_to_end(&mut bytes)?;
    if bytes.len() as u64 != st.len() || stat_identity(&file.metadata()?) != key {
        return Err(StudioError::new("監査データの更新中です"));
    }
    let data: Value = serde_json::from_slice(&bytes)?;
    remember(cache, path, key, data.clone());
    Ok(data)
}

pub fn audit_hash(root: &Path, input: &str) -> Result<String> {
    let path = audit_file(root, input)?;
    let mut file = File::open(&path)?;
    let before = file.metadata()?;
    let key = stat_identity(&before);
    let cache = HASH_CACHE.get_or_init(|| Mutex::new((0, HashMap::new())));
    if let Some(entry) = cache.lock().unwrap().1.get(&path)
        && entry.key == key
    {
        return Ok(entry.value.clone());
    }
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    if stat_identity(&file.metadata()?) != key || stat_identity(&fs::metadata(&path)?) != key {
        return Err(StudioError::new("HTML更新中のため照合できません"));
    }
    let sha = {
        let digest = hasher.finalize();
        let mut s = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write as _;
            let _ = write!(&mut s, "{b:02x}");
        }
        s
    };
    let _ = sha256_hex(&[]);
    remember(cache, path, key, sha.clone());
    Ok(sha)
}

fn validate_preset_audit(a: &Value, i: &Value, short: &Value, normal: &Value) -> Result<()> {
    let rows = i.get("rows").and_then(Value::as_array);
    let a_end = a.get("period_end").and_then(Value::as_str);
    let i_end = i.get("period_end").and_then(Value::as_str);
    if rows.is_none_or(|r| r.len() > 1000)
        || a_end.and_then(parse_iso_ms).is_none()
        || a_end != i_end
    {
        return Err(StudioError::new("監査データの形式・対象時点が不正です"));
    }
    let rows = rows.unwrap();
    let mut ids = HashSet::new();
    for r in rows {
        let id = r.get("id").and_then(Value::as_str);
        if !text_ok(id)
            || !ids.insert(id.unwrap().to_owned())
            || !text_ok(r.get("title").and_then(Value::as_str))
            || !text_ok(r.get("html").and_then(Value::as_str))
            || !sha_ok(r.get("html_sha256").and_then(Value::as_str))
            || r.get("findings")
                .and_then(Value::as_array)
                .is_none_or(|f| f.len() > 100)
        {
            return Err(StudioError::new("監査一覧の動画・SHAが不正です"));
        }
    }
    for &(key, _) in GROUPS {
        let arr = a
            .get(key)
            .and_then(Value::as_array)
            .filter(|v| v.len() <= 2000)
            .ok_or_else(|| StudioError::new("監査判定の一覧が不正です"))?;
        for r in arr {
            let rid = r.get("id").and_then(Value::as_str);
            let inv = rows
                .iter()
                .find(|v| v.get("id").and_then(Value::as_str) == rid);
            let Some(inv) = inv else {
                return Err(StudioError::new("監査判定と一覧のHTML・SHAが一致しません"));
            };
            if !text_ok(r.get("kind").and_then(Value::as_str))
                || !text_ok(r.get("verdict").and_then(Value::as_str))
                || !r.get("evidence").is_some_and(Value::is_object)
                || r.get("html") != inv.get("html")
                || r.get("html_sha256") != inv.get("html_sha256")
            {
                return Err(StudioError::new("監査判定と一覧のHTML・SHAが一致しません"));
            }
        }
    }
    for v in [short, normal] {
        if v.get("videos")
            .and_then(Value::as_array)
            .is_none_or(|arr| arr.len() > 1000)
            || v.get("reviewed_at")
                .and_then(Value::as_str)
                .and_then(parse_iso_ms)
                .is_none()
        {
            return Err(StudioError::new("静止画レビューの形式が不正です"));
        }
    }
    Ok(())
}

fn kind_name(kind: &str) -> Option<&'static str> {
    match kind {
        "short_relative_cast_size" => Some("立ち絵の相対サイズ（場面倍率）"),
        "double_co_cast_sink" => Some("右2人の下端補正"),
        "travel_anchor_difference" => Some("旅の立ち絵の下端位置"),
        "caption_size_below_current_setting" => Some("字幕の設定サイズ"),
        "caption_style_difference" => Some("字幕の形式"),
        "speaker_name_current_rule_difference" => Some("字幕の話者名・名札"),
        "explicit_two_person_short" => Some("ショートの出演者構成"),
        "conditional_half_body_compensation" => Some("条件付き下端補正"),
        _ => None,
    }
}

fn person_label(k: &str) -> &str {
    match k {
        "kiritan" => "きりたん",
        "zunko" => "ずん子",
        "zundamon" => "ずんだもん",
        "metan" => "四国めたん",
        "tsumugi" => "春日部つむぎ",
        other => other,
    }
}

fn style_label(s: &str) -> &str {
    match s {
        "bar" => "バー",
        "band" => "帯",
        "bubble" => "吹き出し",
        other => other,
    }
}

fn audit_values(r: &Value) -> (String, String) {
    let kind = r.get("kind").and_then(Value::as_str).unwrap_or("");
    let e = r.get("evidence").unwrap_or(&Value::Null);
    match kind {
        "short_relative_cast_size" => {
            let basic = e
                .get("basic_cast")
                .and_then(Value::as_object)
                .map(|m| {
                    m.iter()
                        .map(|(k, v)| {
                            format!(
                                "{} {}",
                                person_label(k),
                                v.get("height").unwrap_or(&Value::Null)
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("／")
                })
                .unwrap_or_default();
            let scenes = e
                .get("fixed_scene_scales")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .map(|v| {
                            let sc = v
                                .get("scales")
                                .and_then(Value::as_object)
                                .map(|m| {
                                    m.iter()
                                        .map(|(k, n)| format!("{} {n}倍", person_label(k)))
                                        .collect::<Vec<_>>()
                                        .join("／")
                                })
                                .unwrap_or_default();
                            format!("{sc}（{}場面）", v.get("scenes").unwrap_or(&Value::Null))
                        })
                        .collect::<Vec<_>>()
                        .join("、")
                })
                .unwrap_or_default();
            (
                "基準Jevの素材補正後の高さ: きりたん422・ずん子573・ずんだもん520。場面の追加倍率で相対比を変えない".to_owned(),
                format!("基本高さ: {basic}。場面倍率: {scenes}。顔のピクセル寸法の実測ではない"),
            )
        }
        "double_co_cast_sink" => (
            format!(
                "基準の実効下端補正 {}",
                e.get("preset_offsetY").unwrap_or(&Value::Null)
            ),
            format!(
                "基本 {} ＋ 場面 {} ＝ 実効 {}（対象の会話場面）",
                e.get("global_offsetY").unwrap_or(&Value::Null),
                e.get("scene_dy").unwrap_or(&Value::Null),
                e.get("effective_offsetY").unwrap_or(&Value::Null),
            ),
        ),
        "travel_anchor_difference" => (
            format!(
                "基準下端補正 {}",
                e.get("reference_offsetY").unwrap_or(&Value::Null)
            ),
            format!(
                "設定下端補正 {}。浮遊の破綻とは未断定",
                e.get("actual_offsetY").unwrap_or(&Value::Null)
            ),
        ),
        "caption_size_below_current_setting" => {
            let eq = e
                .get("equivalent_at_1280")
                .and_then(Value::as_f64)
                .map(|n| format!("{n:.2}"))
                .unwrap_or_else(|| "NaN".to_owned());
            (
                format!(
                    "現行の設定標準 {}px（旧基準Jevは44px）",
                    e.get("current_standard").unwrap_or(&Value::Null)
                ),
                format!(
                    "1920幅で {}px、1280幅換算 {eq}px。最終字形の高さは未計測",
                    e.get("actual_size_at_1920").unwrap_or(&Value::Null)
                ),
            )
        }
        "caption_style_difference" => {
            let ref_s = e.get("reference").and_then(Value::as_str).unwrap_or("");
            let act_s = e.get("actual").and_then(Value::as_str).unwrap_or("");
            (
                format!("標準形式: {}", style_label(ref_s)),
                format!("設定形式: {}。個別演出指示を要照合", style_label(act_s)),
            )
        }
        "speaker_name_current_rule_difference" => {
            let flag = |k: &str| match e.get(k).and_then(Value::as_bool) {
                Some(true) => "あり",
                Some(false) => "なし",
                None => "未登録",
            };
            let fin = e
                .get("finished_at")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("不明");
            (
                "2026-10-20以降の現行指定は話者名・名札なし".to_owned(),
                format!(
                    "話者名 {}／名札 {}。完了記録 {fin}。制作当時の違反に数えない",
                    flag("name"),
                    flag("nameTag")
                ),
            )
        }
        "explicit_two_person_short" => {
            let cast = e
                .get("actual_cast")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(person_label)
                        .collect::<Vec<_>>()
                        .join("・")
                })
                .unwrap_or_default();
            (
                "個別制作指示の2人編成を優先".to_owned(),
                format!("出演者: {cast}。3人標準との機械的な差を違反に数えない"),
            )
        }
        "conditional_half_body_compensation" => (
            "きりたん表示時に右2人を下げる実効補正150".to_owned(),
            format!(
                "基本 {} ＋ 場面 {}。基本値だけで違反に数えない",
                e.get("global_offsetY").unwrap_or(&Value::Null),
                e.get("scene_dy").unwrap_or(&Value::Null),
            ),
        ),
        _ => (
            "未対応の監査項目。根拠JSONを確認してください".to_owned(),
            "判定不能".to_owned(),
        ),
    }
}

fn collect_differences(changes: &Value, prefix: &str, out: &mut Vec<(String, String, String)>) {
    let Some(map) = changes.as_object() else {
        return;
    };
    for (key, value) in map {
        let label = match key.as_str() {
            "caption" => "字幕形式",
            "size" => "字幕サイズ",
            "offsetY" => "下端補正",
            "height" => "高さ",
            "side" => "左右位置",
            other => person_label(other),
        };
        let name = format!("{prefix}{label}");
        if let Some(obj) = value.as_object() {
            if obj.contains_key("reference") {
                let r = obj
                    .get("reference")
                    .map(|v| match v {
                        Value::String(s) => style_label(s).to_owned(),
                        other => other.to_string(),
                    })
                    .unwrap_or_default();
                let a = obj
                    .get("actual")
                    .map(|v| match v {
                        Value::String(s) => style_label(s).to_owned(),
                        other => other.to_string(),
                    })
                    .unwrap_or_default();
                out.push((name, r, a));
            } else {
                collect_differences(value, &format!("{name}・"), out);
            }
        }
    }
}

fn inventory_items(row: &Value, at: &str, ref_idx: usize) -> Vec<Value> {
    let mut result = Vec::new();
    if let Some(findings) = row.get("findings").and_then(Value::as_array) {
        for f in findings {
            let kind = f.get("kind").and_then(Value::as_str).unwrap_or("");
            if matches!(
                kind,
                "caption_baseline_difference" | "global_cast_geometry_difference"
            ) {
                let mut diffs = Vec::new();
                if let Some(ch) = f.get("changes") {
                    collect_differences(ch, "", &mut diffs);
                }
                for (name, reference, actual) in diffs {
                    result.push(json!({
                        "category": "参考抽出・未判定",
                        "name": name,
                        "reference": format!("歴史的な抽出基準: {reference}（現行標準とは限りません）"),
                        "actual": format!("HTMLの設定値: {actual}"),
                        "verdict": "抽出差だけでは違反としません。個別指示・場面補正・現行ルールを反映した判定は上の監査項目を優先します",
                        "at": at,
                        "refs": [ref_idx],
                    }));
                }
            }
        }
    }
    result
}

fn load_complete_audit(root: &Path, p: &Value) -> Result<Option<Value>> {
    let source = match read_audit_json(root, ".yukkuri-studio/audit-source.json") {
        Ok(s) => s,
        Err(e) if e.is_enoent() => return Ok(None),
        Err(e) => return Err(e),
    };
    let index_path = source.get("index").and_then(Value::as_str);
    if source.get("version").and_then(Value::as_u64) != Some(1)
        || !text_ok(index_path)
        || !index_path.unwrap().ends_with(".json")
    {
        return Err(StudioError::new("全件調査の参照設定が不正です"));
    }
    let index = read_audit_json(root, index_path.unwrap())?;
    let rows = index.get("rows").and_then(Value::as_array);
    if index.get("version").and_then(Value::as_u64) != Some(1)
        || rows.is_none_or(|r| r.len() > 1000)
        || index
            .get("checked_at")
            .and_then(Value::as_str)
            .and_then(parse_iso_ms)
            .is_none()
    {
        return Err(StudioError::new("全件調査の索引が不正です"));
    }
    let rows = rows.unwrap();
    let mut ids = HashSet::new();
    for entry in rows {
        let eid = entry.get("id").and_then(Value::as_str);
        if !text_ok(eid)
            || !ids.insert(eid.unwrap().to_owned())
            || !text_ok(entry.get("record").and_then(Value::as_str))
            || !sha_ok(entry.get("record_sha256").and_then(Value::as_str))
        {
            return Err(StudioError::new(
                "全件調査の索引に不正・重複レコードがあります",
            ));
        }
    }
    let pid = p.get("id").and_then(Value::as_str).unwrap_or("");
    let Some(entry) = rows
        .iter()
        .find(|r| r.get("id").and_then(Value::as_str) == Some(pid))
    else {
        return Ok(Some(json!({
            "status": "missing",
            "message": "この動画は全件調査後の追加などにより調査記録がありません。未検査です。",
            "items": [],
            "files": [],
        })));
    };

    let rec_path = entry.get("record").and_then(Value::as_str).unwrap();
    let rec_sha = entry.get("record_sha256").and_then(Value::as_str).unwrap();
    let mut record = read_audit_json(root, rec_path)?;
    if audit_hash(root, rec_path)? != rec_sha {
        return Err(StudioError::new("全件調査の記録SHAが索引と一致しません"));
    }
    if serde_json::to_string(&record)?.len() > 512 * 1024 {
        return Err(StudioError::new("動画別調査記録が表示上限を超えています"));
    }

    let items = record.get("items").and_then(Value::as_array);
    let files = record.get("files").and_then(Value::as_array);
    let visuals = record.get("visuals").and_then(Value::as_array);
    let source_refs = record.get("sourceRefs").and_then(Value::as_array);
    let extracted_ok = record.get("extractedItems").is_none_or(|v| v.is_array());
    if record.get("id").and_then(Value::as_str) != Some(pid)
        || record.get("status").and_then(Value::as_str) != Some("loaded")
        || !text_ok(record.get("title").and_then(Value::as_str))
        || record
            .get("at")
            .and_then(Value::as_str)
            .and_then(parse_iso_ms)
            .is_none()
        || items.is_none_or(|a| a.len() > 128)
        || files.is_none_or(|a| a.len() > 500)
        || visuals.is_none_or(|a| a.len() > 128)
        || source_refs.is_none()
        || !extracted_ok
    {
        return Err(StudioError::new("動画別調査記録の形式が不正です"));
    }
    if record.get("html") != entry.get("html")
        || record.get("html_sha256") != entry.get("html_sha256")
        || (!record.get("html").is_none_or(Value::is_null)
            && (!text_ok(record.get("html").and_then(Value::as_str))
                || !sha_ok(record.get("html_sha256").and_then(Value::as_str))))
    {
        return Err(StudioError::new("全件調査のHTML・SHAが索引と一致しません"));
    }

    let files = files.unwrap();
    for file in files {
        if !text_ok(file.get("path").and_then(Value::as_str))
            || !text_ok(file.get("label").and_then(Value::as_str))
            || (file.get("sha").is_some_and(|v| !v.is_null())
                && !sha_ok(file.get("sha").and_then(Value::as_str)))
        {
            return Err(StudioError::new("調査の根拠情報が不正です"));
        }
    }
    let valid_refs = |refs: Option<&Value>| {
        refs.and_then(Value::as_array).is_some_and(|arr| {
            arr.iter()
                .all(|n| n.as_u64().is_some_and(|idx| (idx as usize) < files.len()))
        })
    };
    for item in items.unwrap() {
        let fields_ok = ["name", "category", "verdict", "reference", "actual"]
            .iter()
            .all(|k| text_ok(item.get(*k).and_then(Value::as_str)));
        if !fields_ok || !valid_refs(item.get("refs")) {
            return Err(StudioError::new("調査項目・根拠番号が不正です"));
        }
    }
    if let Some(ext) = record.get("extractedItems").and_then(Value::as_array) {
        for item in ext {
            let fields_ok = ["name", "verdict", "reference", "actual"]
                .iter()
                .all(|k| text_ok(item.get(*k).and_then(Value::as_str)));
            if !fields_ok {
                return Err(StudioError::new("参考抽出の形式が不正です"));
            }
        }
    }
    for visual in visuals.unwrap() {
        if !text_ok(visual.get("summary").and_then(Value::as_str))
            || !text_ok(visual.get("scope").and_then(Value::as_str))
            || !valid_refs(visual.get("refs"))
        {
            return Err(StudioError::new("静止画の調査記録が不正です"));
        }
    }
    if !valid_refs(record.get("sourceRefs")) {
        return Err(StudioError::new("調査資料一覧の根拠番号が不正です"));
    }

    let rec_html = record
        .get("html")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let rec_html_sha = record
        .get("html_sha256")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let mut freshness = "unknown";
    let mut current_sha: Option<String> = None;
    let mut html_message = if rec_html.is_some() {
        "現在のHTMLを照合できません。過去の調査記録です"
    } else {
        "調査時はHTML未生成・未検査です。生成後の確認は別途必要です"
    };
    if let Some(ref rh) = rec_html
        && let Ok(path) = artifact_path(root, pid, "movie", Some(p))
        && let Ok(recorded) = audit_file(root, rh)
        && let Ok(actual) = fs::canonicalize(&path)
    {
        if actual != recorded {
            freshness = "stale";
            html_message = "現在の成果物と調査対象のパスが異なります。再確認が必要です";
        } else if let Ok(sha) = audit_hash(root, &path.to_string_lossy()) {
            let is_cur = Some(sha.as_str()) == rec_html_sha.as_deref();
            current_sha = Some(sha);
            freshness = if is_cur { "current" } else { "stale" };
            html_message = if is_cur {
                "現在のHTMLとSHA一致（全尺・音声・内容の合格を意味しません）"
            } else {
                "HTML更新済み・調査結果は過去の記録です。再確認が必要です"
            };
        }
    }

    let obj = record.as_object_mut().unwrap();
    obj.insert(
        "sha".to_owned(),
        rec_html_sha.map(Value::String).unwrap_or(Value::Null),
    );
    obj.insert("freshness".to_owned(), Value::String(freshness.to_owned()));
    obj.insert(
        "currentSha".to_owned(),
        current_sha.map(Value::String).unwrap_or(Value::Null),
    );
    obj.insert(
        "htmlMessage".to_owned(),
        Value::String(html_message.to_owned()),
    );
    obj.insert(
        "sourceKind".to_owned(),
        Value::String("all-videos".to_owned()),
    );
    Ok(Some(record))
}

pub fn load_audit(root: &Path, p: &Value) -> Value {
    match load_audit_inner(root, p) {
        Ok(v) => v,
        Err(e) => {
            if e.is_enoent() {
                json!({
                    "status": "missing",
                    "message": "監査資料が揃っていません。未検査です。",
                    "items": [],
                    "files": [],
                })
            } else {
                json!({
                    "status": "invalid",
                    "message": format!("監査資料を読み込めません。判定不能: {}", e.message),
                    "items": [],
                    "files": [],
                })
            }
        }
    }
}

fn load_audit_inner(root: &Path, p: &Value) -> Result<Value> {
    if let Some(complete) = load_complete_audit(root, p)? {
        return Ok(complete);
    }
    let a = read_audit_json(root, &format!("{AUDIT_DIRECTORY}/assessment.json"))?;
    let i = read_audit_json(root, &format!("{AUDIT_DIRECTORY}/inventory.json"))?;
    let short = read_audit_json(root, &format!("{AUDIT_DIRECTORY}/short-visual-review.json"))?;
    let normal = read_audit_json(
        root,
        &format!("{AUDIT_DIRECTORY}/normal-visual-spotcheck.json"),
    )?;
    validate_preset_audit(&a, &i, &short, &normal)?;

    let pid = p.get("id").and_then(Value::as_str).unwrap_or("");
    let Some(row) = i.get("rows").and_then(Value::as_array).and_then(|rows| {
        rows.iter()
            .find(|r| r.get("id").and_then(Value::as_str) == Some(pid))
    }) else {
        return Ok(json!({
            "status": "missing",
            "message": "この動画の監査結果はありません。未検査です。",
            "items": [],
            "files": [],
        }));
    };

    let row_html = row.get("html").and_then(Value::as_str).unwrap_or("");
    let row_sha = row.get("html_sha256").and_then(Value::as_str).unwrap_or("");
    let mut current_sha: Option<String> = None;
    let mut freshness = "unknown";
    let mut html_message = "現在のHTMLを照合できません";

    if let Ok(path) = artifact_path(root, pid, "movie", Some(p))
        && let Ok(recorded) = audit_file(root, row_html)
    {
        let same_path =
            path == recorded || fs::canonicalize(&path).is_ok_and(|actual| actual == recorded);
        if !same_path {
            freshness = "stale";
            html_message = "現在の成果物と監査対象のパスが異なります。再確認が必要です";
        } else if let Ok(sha) = audit_hash(root, &path.to_string_lossy()) {
            let is_cur = sha == row_sha;
            current_sha = Some(sha);
            freshness = if is_cur { "current" } else { "stale" };
            html_message = if is_cur {
                "現在のHTMLとSHA一致（合格を意味しません）"
            } else {
                "HTML更新済み・監査結果は過去の記録です。再確認が必要です"
            };
        }
    }

    let mut files: Vec<Value> = Vec::new();
    let mut add_file = |path: Option<&str>, label: &str, sha: Option<&str>| -> Option<usize> {
        let path = path?;
        if let Some(pos) = files
            .iter()
            .position(|f| f.get("path").and_then(Value::as_str) == Some(path))
        {
            return Some(pos);
        }
        let idx = files.len();
        files.push(json!({
            "path": path,
            "label": label,
            "sha": if sha_ok(sha) { json!(sha.unwrap()) } else { Value::Null },
        }));
        Some(idx)
    };

    let mut sources: HashMap<&str, usize> = HashMap::new();
    for name in [
        "assessment.json",
        "inventory.json",
        "REPORT.md",
        "short-visual-review.json",
        "normal-visual-spotcheck.json",
        "findings.csv",
    ] {
        let full = format!("{AUDIT_DIRECTORY}/{name}");
        if let Some(idx) = add_file(Some(&full), name, None) {
            sources.insert(name, idx);
        }
    }

    let mut reviews: Vec<(Value, String, usize)> = Vec::new();
    let short_rev_at = short
        .get("reviewed_at")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let short_src = sources["short-visual-review.json"];
    if let Some(arr) = short.get("videos").and_then(Value::as_array) {
        for v in arr {
            let at = v
                .get("reviewed_at")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| short_rev_at.clone());
            reviews.push((v.clone(), at, short_src));
        }
    }
    if let Some(extra) = short
        .get("additional_in_production_review")
        .filter(|v| !v.is_null())
    {
        let at = extra
            .get("reviewed_at")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| short_rev_at.clone());
        reviews.push((extra.clone(), at, short_src));
    }
    let normal_rev_at = normal
        .get("reviewed_at")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let normal_src = sources["normal-visual-spotcheck.json"];
    if let Some(arr) = normal.get("videos").and_then(Value::as_array) {
        for v in arr {
            reviews.push((v.clone(), normal_rev_at.clone(), normal_src));
        }
    }

    let html_dir = Path::new(row_html)
        .parent()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    let html_dir_name = Path::new(&html_dir)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    let mut visuals = Vec::new();
    for (v, at, src_idx) in reviews {
        let folder_match = v.get("folder").and_then(Value::as_str) == Some(&html_dir);
        let vid_match = v.get("video_id").and_then(Value::as_str) == Some(&html_dir_name);
        if !folder_match && !vid_match {
            continue;
        }
        let mut refs = vec![src_idx];
        if let Some(imgs) = v.get("reviewed_images").and_then(Value::as_array) {
            for im in imgs {
                if let Some(idx) = add_file(
                    im.get("path").and_then(Value::as_str),
                    "確認画像",
                    im.get("sha256").and_then(Value::as_str),
                ) {
                    refs.push(idx);
                }
            }
        } else if let Some(idx) = add_file(
            v.get("image_path").and_then(Value::as_str),
            "確認画像",
            v.get("image_sha256").and_then(Value::as_str),
        ) {
            refs.push(idx);
        }
        let summary = v
            .get("finding")
            .or_else(|| v.get("visible_evidence"))
            .or_else(|| v.get("judgement"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let scope = v
            .get("scope")
            .or_else(|| v.get("sample_scope"))
            .and_then(Value::as_str)
            .unwrap_or("保存済み静止画の限定確認");
        visuals.push(json!({
            "at": at,
            "summary": summary,
            "scope": scope,
            "refs": refs,
        }));
    }

    let a_end = a.get("period_end").and_then(Value::as_str).unwrap_or("");
    let i_end = i.get("period_end").and_then(Value::as_str).unwrap_or("");
    let mut items = Vec::new();
    let expected = row
        .get("expected_by_series")
        .and_then(Value::as_str)
        .unwrap_or("");
    let preset = row.get("preset").and_then(Value::as_str).unwrap_or("");
    let preset_verdict = if !preset.is_empty() && !expected.is_empty() {
        if preset == expected {
            "抽出したプリセット名は一致（全体合格ではありません）"
        } else {
            "プリセット名が不一致・要確認"
        }
    } else {
        "未検査・判定不能"
    };
    items.push(json!({
        "category": "設定値の照合",
        "name": "シリーズのプリセット名",
        "reference": if expected.is_empty() { "未登録" } else { expected },
        "actual": if preset.is_empty() { "未登録" } else { preset },
        "verdict": preset_verdict,
        "at": i_end,
        "refs": [sources["inventory.json"]],
    }));

    for &(key, category) in GROUPS {
        if let Some(arr) = a.get(key).and_then(Value::as_array) {
            for r in arr
                .iter()
                .filter(|r| r.get("id").and_then(Value::as_str) == Some(pid))
            {
                let (reference, actual) = audit_values(r);
                let k = r.get("kind").and_then(Value::as_str).unwrap_or("");
                let mapped = kind_name(k);
                items.push(json!({
                    "category": if mapped.is_some() { category } else { "未検査・判定不能" },
                    "name": mapped.unwrap_or("未対応の監査項目"),
                    "reference": reference,
                    "actual": actual,
                    "verdict": r.get("verdict").and_then(Value::as_str).unwrap_or(""),
                    "at": a_end,
                    "refs": [sources["assessment.json"], sources["REPORT.md"]],
                }));
            }
        }
    }

    let extracted_items = inventory_items(row, i_end, sources["inventory.json"]);
    items.push(json!({
        "category": "未検査・判定不能",
        "name": "全尺・音声・投稿映像・最終字形の実測",
        "reference": "各項目を同じ対象HTML・映像に対応させて確認",
        "actual": "今回の保存データでは未検査",
        "verdict": "全尺目視・全フレーム・音声・YouTube掲載映像との照合は実施していません",
        "at": Value::Null,
        "refs": [sources["REPORT.md"]],
    }));

    let raw_findings = row
        .get("findings")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let mut source_refs: Vec<usize> = sources.values().copied().collect();
    source_refs.sort();

    Ok(json!({
        "status": "loaded",
        "title": row.get("title"),
        "series": row.get("series"),
        "videoType": row.get("video_type"),
        "html": row_html,
        "sha": row_sha,
        "currentSha": current_sha,
        "freshness": freshness,
        "htmlMessage": html_message,
        "at": a_end,
        "items": items,
        "extractedItems": extracted_items,
        "visuals": visuals,
        "files": files,
        "rawFindings": raw_findings,
        "sourceRefs": source_refs,
    }))
}

#[derive(Clone, Debug)]
pub struct AuditEvidenceResult {
    pub path: PathBuf,
    pub kind: &'static str,
    pub label: String,
}

pub fn audit_evidence(root: &Path, p: &Value, index_str: &str) -> Result<AuditEvidenceResult> {
    let valid_idx = !index_str.is_empty()
        && index_str.len() <= 4
        && (index_str == "0" || !index_str.starts_with('0'))
        && index_str.bytes().all(|b| b.is_ascii_digit());
    if !valid_idx {
        return Err(StudioError::new("根拠番号が不正です"));
    }
    let idx: usize = index_str
        .parse()
        .map_err(|_| StudioError::new("根拠番号が不正です"))?;
    let audit = load_audit(root, p);
    let entry = audit
        .get("files")
        .and_then(Value::as_array)
        .and_then(|arr| arr.get(idx))
        .ok_or_else(|| StudioError::new("根拠ファイルが見つかりません"))?;
    let entry_path = entry.get("path").and_then(Value::as_str).unwrap_or("");
    let path = audit_file(root, entry_path)?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{}", e.to_lowercase()))
        .unwrap_or_default();
    if !matches!(
        ext.as_str(),
        ".json"
            | ".md"
            | ".csv"
            | ".txt"
            | ".srt"
            | ".vtt"
            | ".py"
            | ".js"
            | ".mjs"
            | ".png"
            | ".jpg"
            | ".jpeg"
            | ".webp"
    ) {
        return Err(StudioError::new("表示できない根拠形式です"));
    }
    if let Some(expected_sha) = entry.get("sha").and_then(Value::as_str) {
        let current_sha = audit_hash(root, &path.to_string_lossy())?;
        if current_sha != expected_sha {
            return Err(StudioError::new(
                "根拠ファイルのSHAが監査記録から変わっています。再確認してください",
            ));
        }
    }
    let kind = if matches!(ext.as_str(), ".png" | ".jpg" | ".jpeg" | ".webp") {
        "image"
    } else {
        "text"
    };
    let label = entry
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let _ = is_within_dir;
    Ok(AuditEvidenceResult { path, kind, label })
}
