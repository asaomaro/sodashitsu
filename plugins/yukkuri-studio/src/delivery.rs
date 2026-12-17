use crate::{
    Result, StudioError, format_iso_ms, format_jst, format_jst_datetime_local, now_ms, parse_iso_ms,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::OnceLock;
use time::{OffsetDateTime, UtcOffset};

pub const PUBLICATION_LABELS: &[(&str, &str)] = &[
    ("none", "投稿しない"),
    ("private", "非公開"),
    ("unlisted", "限定公開"),
    ("public", "公開"),
    ("scheduled", "予約公開"),
];

pub fn publication_label(mode: &str) -> Option<&'static str> {
    PUBLICATION_LABELS
        .iter()
        .find(|(k, _)| *k == mode)
        .map(|(_, v)| *v)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Publication {
    pub mode: String,
    #[serde(rename = "publishAt", skip_serializing_if = "Option::is_none")]
    pub publish_at: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeliverySettings {
    #[serde(rename = "videoType")]
    pub video_type: String,
    pub publication: Publication,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeliverySummary {
    pub video_type: String,
    pub publication: String,
    pub time: String,
}

pub fn script_video_type(script: &str) -> Option<String> {
    static RE_HEADER: OnceLock<Regex> = OnceLock::new();
    static RE_FORMAT: OnceLock<Regex> = OnceLock::new();
    static RE_TITLE: OnceLock<Regex> = OnceLock::new();
    static RE_PRESET: OnceLock<Regex> = OnceLock::new();

    let re_header = RE_HEADER
        .get_or_init(|| Regex::new(r"(?s)^---[ \t]*\r?\n(.*?)\r?\n---[ \t]*(?:\r?\n|$)").unwrap());
    let re_format =
        RE_FORMAT.get_or_init(|| Regex::new(r"(?mi)^format:[ \t]*([^\r\n]*)$").unwrap());
    let re_title = RE_TITLE.get_or_init(|| Regex::new(r"(?m)^title:[ \t]*\S").unwrap());
    let re_preset = RE_PRESET.get_or_init(|| Regex::new(r"(?m)^preset:[ \t]*\S").unwrap());

    let stripped = script.strip_prefix('\u{feff}').unwrap_or(script);
    let header = re_header.captures(stripped)?.get(1)?.as_str();
    if let Some(cap) = re_format.captures(header) {
        let format = cap.get(1)?.as_str().trim().to_lowercase();
        if matches!(format.as_str(), "short" | "shorts" | "ショート" | "縦") {
            return Some("short".to_owned());
        }
        if format == "normal" {
            return Some("normal".to_owned());
        }
        return None;
    }
    if re_title.is_match(header) && re_preset.is_match(header) {
        return Some("normal".to_owned());
    }
    None
}

fn check_local_matches_ms(ms: i64, offset_secs: i32, expected_prefix: &str) -> bool {
    let Ok(dt) = OffsetDateTime::from_unix_timestamp_nanos((ms as i128) * 1_000_000) else {
        return false;
    };
    let Ok(offset) = UtcOffset::from_whole_seconds(offset_secs) else {
        return false;
    };
    let local = dt.to_offset(offset);
    let formatted = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        local.year(),
        u8::from(local.month()),
        local.day(),
        local.hour(),
        local.minute(),
        local.second()
    );
    formatted.starts_with(expected_prefix)
}

pub fn delivery_options(
    input: Option<&Value>,
    now_millis: Option<i64>,
) -> Result<DeliverySettings> {
    let now = now_millis.unwrap_or_else(now_ms);
    let video_type = input
        .and_then(|v| v.get("videoType"))
        .and_then(Value::as_str)
        .unwrap_or("normal");
    let mode = input
        .and_then(|v| {
            v.get("publishMode").and_then(Value::as_str).or_else(|| {
                v.get("publication")
                    .and_then(|p| p.get("mode"))
                    .and_then(Value::as_str)
            })
        })
        .unwrap_or("none");

    if video_type != "normal" && video_type != "short" {
        return Err(StudioError::new(
            "動画種別は通常またはショートを選んでください",
        ));
    }
    if publication_label(mode).is_none() {
        return Err(StudioError::new("YouTube投稿設定を選んでください"));
    }

    let mut publication = Publication {
        mode: mode.to_owned(),
        publish_at: None,
    };

    if mode == "scheduled" {
        static RE_LOCAL: OnceLock<Regex> = OnceLock::new();
        static RE_TZ: OnceLock<Regex> = OnceLock::new();
        let re_local =
            RE_LOCAL.get_or_init(|| Regex::new(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$").unwrap());
        let re_tz = RE_TZ.get_or_init(|| {
            Regex::new(
                r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?(Z|([+-])(\d{2}):(\d{2}))$",
            )
            .unwrap()
        });

        let raw = input
            .and_then(|v| {
                v.get("publishAt")
                    .or_else(|| v.get("publication").and_then(|p| p.get("publishAt")))
            })
            .and_then(Value::as_str)
            .ok_or_else(|| StudioError::new("予約公開日時を入力してください"))?;

        let value = if re_local.is_match(raw) {
            let full = format!("{raw}:00+09:00");
            let ms =
                parse_iso_ms(&full).ok_or_else(|| StudioError::new("予約公開日時が不正です"))?;
            if !check_local_matches_ms(ms, 9 * 3600, raw) {
                return Err(StudioError::new("予約公開日時が不正です"));
            }
            full
        } else if re_tz.is_match(raw) {
            raw.to_owned()
        } else {
            return Err(StudioError::new("予約公開日時にはタイムゾーンが必要です"));
        };

        let ms = parse_iso_ms(&value).ok_or_else(|| StudioError::new("予約公開日時が不正です"))?;
        if ms <= now {
            return Err(StudioError::new(
                "予約公開日時は未来の日時を指定してください",
            ));
        }

        let caps = re_tz
            .captures(&value)
            .ok_or_else(|| StudioError::new("予約公開日時が不正です"))?;
        let offset_secs = if caps.get(1).map(|m| m.as_str()) == Some("Z") {
            0
        } else {
            let sign = if caps.get(2).map(|m| m.as_str()) == Some("+") {
                1
            } else {
                -1
            };
            let hh: i32 = caps.get(3).unwrap().as_str().parse().unwrap_or(0);
            let mm: i32 = caps.get(4).unwrap().as_str().parse().unwrap_or(0);
            if hh > 23 || mm > 59 {
                return Err(StudioError::new("予約公開日時が不正です"));
            }
            sign * (hh * 3600 + mm * 60)
        };
        if !check_local_matches_ms(ms, offset_secs, &value[..19]) {
            return Err(StudioError::new("予約公開日時が不正です"));
        }
        publication.publish_at = Some(format_iso_ms(ms));
    }

    Ok(DeliverySettings {
        video_type: video_type.to_owned(),
        publication,
    })
}

pub fn delivery_fields(project: Option<&Value>) -> String {
    let vtype = project
        .and_then(|p| p.get("videoType"))
        .and_then(Value::as_str)
        .unwrap_or("normal");
    let mode = project
        .and_then(|p| p.get("publication"))
        .and_then(|p| p.get("mode"))
        .and_then(Value::as_str)
        .unwrap_or("none");
    let time_val = project
        .and_then(|p| p.get("publication"))
        .and_then(|p| p.get("publishAt"))
        .and_then(Value::as_str)
        .map(format_jst_datetime_local)
        .unwrap_or_default();

    let mode_opts: String = PUBLICATION_LABELS
        .iter()
        .map(|(k, label)| {
            format!(
                "<option value=\"{k}\"{}>{label}</option>",
                if mode == *k { " selected" } else { "" }
            )
        })
        .collect();

    format!(
        "<label>動画種別<select name=\"videoType\"><option value=\"normal\"{}>通常動画</option><option value=\"short\"{}>ショート動画</option></select></label><label>完成後のYouTube投稿<select name=\"publishMode\" data-publication-mode>{mode_opts}</select></label><label data-publish-time{}>予約公開日時（日本時間）<input type=\"datetime-local\" name=\"publishAt\" value=\"{time_val}\"{}></label>",
        if vtype == "normal" { " selected" } else { "" },
        if vtype == "short" { " selected" } else { "" },
        if mode == "scheduled" { "" } else { " hidden" },
        if mode == "scheduled" {
            " required"
        } else {
            " disabled"
        }
    )
}

pub fn delivery_summary(p: &Value) -> DeliverySummary {
    let vtype = match p.get("videoType").and_then(Value::as_str) {
        Some("short") => "ショート動画",
        Some("normal") => "通常動画",
        _ => "未確認",
    };
    let mode = p
        .get("publication")
        .and_then(|pub_| pub_.get("mode"))
        .and_then(Value::as_str);
    let publication = mode.and_then(publication_label).unwrap_or("未設定");
    let time = p
        .get("publication")
        .and_then(|pub_| pub_.get("publishAt"))
        .and_then(Value::as_str)
        .and_then(format_jst)
        .map(|t| format!("{t} JST"))
        .unwrap_or_default();
    DeliverySummary {
        video_type: vtype.to_owned(),
        publication: publication.to_owned(),
        time,
    }
}
