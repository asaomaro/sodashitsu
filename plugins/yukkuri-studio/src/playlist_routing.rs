use crate::series::SERIES_NAMES;
use crate::{Result, StudioError, is_within_dir};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlaylistTarget {
    pub id: String,
    pub title: String,
    #[serde(rename = "channelId")]
    pub channel_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlaylistRouting {
    pub version: u32,
    #[serde(rename = "bySeries")]
    pub by_series: HashMap<String, HashMap<String, PlaylistTarget>>,
}

fn valid_playlist_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn read_playlist_routing(root: &Path) -> Result<Option<PlaylistRouting>> {
    let path = root.join(".yukkuri-studio").join("playlist-routing.json");
    let st = match fs::symlink_metadata(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let base = fs::canonicalize(root)?;
    let actual = fs::canonicalize(&path)?;
    if !st.is_file() || st.len() > 65536 || !is_within_dir(&base, &actual) {
        return Err(StudioError::new(
            "シリーズ別プレイリスト設定の保存先・サイズが不正です",
        ));
    }
    let text = fs::read_to_string(&path)?;
    let raw: Value = serde_json::from_str(&text)?;
    if raw.get("version").and_then(Value::as_u64) != Some(1) {
        return Err(StudioError::new("シリーズ別プレイリスト設定が不正です"));
    }
    let by_series_obj = raw
        .get("bySeries")
        .and_then(Value::as_object)
        .ok_or_else(|| StudioError::new("シリーズ別プレイリスト設定が不正です"))?;

    let mut by_series = HashMap::new();
    for (series, types_val) in by_series_obj {
        if !SERIES_NAMES.contains(&series.as_str()) {
            return Err(StudioError::new("プレイリスト設定のシリーズが不正です"));
        }
        let types_obj = types_val
            .as_object()
            .ok_or_else(|| StudioError::new("プレイリスト設定の対象が不正です"))?;
        let mut type_map = HashMap::new();
        for (vtype, p) in types_obj {
            if vtype != "normal" && vtype != "short" {
                return Err(StudioError::new("プレイリスト設定の対象が不正です"));
            }
            let id = p.get("id").and_then(Value::as_str);
            let title = p.get("title").and_then(Value::as_str);
            let channel_id = p.get("channelId").and_then(Value::as_str);
            match (id, title, channel_id) {
                (Some(id), Some(title), Some(channel_id)) if valid_playlist_id(id) => {
                    type_map.insert(
                        vtype.clone(),
                        PlaylistTarget {
                            id: id.to_owned(),
                            title: title.to_owned(),
                            channel_id: channel_id.to_owned(),
                        },
                    );
                }
                _ => return Err(StudioError::new("プレイリスト設定の対象が不正です")),
            }
        }
        by_series.insert(series.clone(), type_map);
    }

    Ok(Some(PlaylistRouting {
        version: 1,
        by_series,
    }))
}

pub fn apply_playlist_routing(project: &mut Value, routing: Option<&PlaylistRouting>) {
    let Some(routing) = routing else {
        return;
    };
    let source = project
        .get("youtubePlaylistSource")
        .and_then(Value::as_str)
        .unwrap_or("");
    if source == "explicit" {
        return;
    }
    if project.get("youtubePlaylists").is_some_and(Value::is_array) && source != "series-default" {
        return;
    }
    let raw_series = crate::series::series_of(project);
    let series = match raw_series.as_str() {
        "naze" => "kaisetsu",
        "top10" => "ranking",
        other => other,
    };
    let video_type = project
        .get("videoType")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let Some(target) = routing
        .by_series
        .get(series)
        .and_then(|m| m.get(video_type.as_str()))
    else {
        return;
    };
    if let Some(obj) = project.as_object_mut() {
        obj.insert("youtubePlaylists".to_owned(), json!([target]));
        obj.insert(
            "youtubePlaylistSource".to_owned(),
            Value::String("series-default".to_owned()),
        );
        obj.insert(
            "youtubePlaylistRoute".to_owned(),
            json!({ "series": series, "videoType": video_type }),
        );
    }
}
