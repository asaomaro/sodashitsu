use crate::{Result, StudioError};
use serde_json::Value;

pub const SERIES_CHOICES: &[(&str, &str)] = &[
    ("10sen", "10選"),
    ("kaisetsu", "解説"),
    ("tabi", "旅"),
    ("ranking", "ランキング"),
    ("konto", "コント"),
    ("mv", "MV"),
];

pub const SERIES_NAMES: &[&str] = &["10sen", "kaisetsu", "tabi", "ranking", "konto", "mv"];

pub const MV_STAGE_NAMES: &[&str] = &[
    "企画・原曲確認",
    "参考・画風検討",
    "曲構成・演出設計",
    "歌詞・表示時刻",
    "素材・生成画像",
    "採用マスター確認",
    "MV組立",
    "映像・音声の検査",
    "公開準備",
];

pub fn series_of_fields(
    series: Option<&str>,
    imported_series: Option<&str>,
    work_dir: Option<&str>,
) -> String {
    if let Some(s) = series.filter(|s| !s.is_empty()) {
        return s.to_owned();
    }
    if let Some(s) = imported_series.filter(|s| !s.is_empty()) {
        return s.to_owned();
    }
    if let Some(dir) = work_dir {
        let norm = dir.replace('\\', "/");
        if let Some(rest) = norm.strip_prefix("videos/")
            && let Some(slash) = rest.find('/')
        {
            let seg = &rest[..slash];
            if !seg.is_empty() {
                return seg.to_owned();
            }
        }
    }
    String::new()
}

pub fn series_of(project: &Value) -> String {
    series_of_fields(
        project.get("series").and_then(Value::as_str),
        project
            .get("imported")
            .and_then(|i| i.get("series"))
            .and_then(Value::as_str),
        project.get("workDir").and_then(Value::as_str),
    )
}

pub fn is_mv(project: &Value) -> bool {
    series_of(project) == "mv"
}

pub fn assert_dialogue_job(project: &Value) -> Result<()> {
    if is_mv(project) {
        return Err(StudioError::new(
            "MVは専用の制作手順を使います。「担当・指示」からMVの制作・検査を依頼してください",
        ));
    }
    Ok(())
}
