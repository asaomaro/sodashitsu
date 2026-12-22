use crate::model::artifact_path;
use crate::{Result, StudioError, now_ms, sha256_hex, stat_dev, stat_ino, stat_mtime_ms};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::io::Read;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LIMIT: usize = 2 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ThumbnailStamp {
    pub size: u64,
    #[serde(rename = "mtimeMs")]
    pub mtime_ms: i64,
    pub ino: u64,
    pub dev: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ThumbnailDescriptor {
    pub id: String,
    pub project: String,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stamp: Option<ThumbnailStamp>,
    #[serde(rename = "videoId", skip_serializing_if = "Option::is_none")]
    pub video_id: Option<String>,
}

pub struct ThumbnailData {
    pub id: String,
    pub project: String,
    pub mime: &'static str,
    pub data: Vec<u8>,
}

pub fn detect_mime(data: &[u8]) -> Result<&'static str> {
    if data.len() >= 8 && data[..8] == [137, 80, 78, 71, 13, 10, 26, 10] {
        return Ok("image/png");
    }
    if data.len() >= 3 && data[0] == 255 && data[1] == 216 && data[2] == 255 {
        return Ok("image/jpeg");
    }
    if data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        return Ok("image/webp");
    }
    Err(StudioError::new("サムネイルの画像形式を確認できません"))
}

fn youtube_video_id_from_url(url: &str) -> Option<&str> {
    let id = url.strip_prefix("https://youtu.be/")?;
    if id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        Some(id)
    } else {
        None
    }
}

pub fn thumbnail_descriptor(root: &Path, project: &Value) -> Option<ThumbnailDescriptor> {
    let project_id = project.get("id").and_then(Value::as_str).unwrap_or("");
    if let Ok(path) = artifact_path(root, project_id, "thumbnail", Some(project))
        && let Ok(st) = fs::symlink_metadata(&path)
        && st.is_file()
        && st.len() > 0
        && st.len() <= LIMIT as u64
    {
        let mtime_ms = stat_mtime_ms(&st);
        let path_str = path.to_string_lossy().into_owned();
        let hash_input =
            json!([project_id, path_str, st.len(), mtime_ms, stat_ino(&st)]).to_string();
        let id = sha256_hex(hash_input.as_bytes());
        return Some(ThumbnailDescriptor {
            id,
            project: project_id.to_owned(),
            source: "local".to_owned(),
            path: Some(path_str),
            stamp: Some(ThumbnailStamp {
                size: st.len(),
                mtime_ms,
                ino: stat_ino(&st),
                dev: stat_dev(&st),
            }),
            video_id: None,
        });
    }

    let upload = project
        .get("completion")
        .and_then(|c| c.get("upload"))
        .and_then(Value::as_str);
    if upload == Some("deleted") {
        return None;
    }
    let url = project
        .get("completion")
        .and_then(|c| c.get("url"))
        .and_then(Value::as_str)?;
    let vid = youtube_video_id_from_url(url)?;
    let hour_bucket = now_ms() / 3_600_000;
    Some(ThumbnailDescriptor {
        id: format!("youtube-{vid}-{hour_bucket}"),
        project: project_id.to_owned(),
        source: "youtube".to_owned(),
        path: None,
        stamp: None,
        video_id: Some(vid.to_owned()),
    })
}

pub async fn read_thumbnail(root: &Path, project: &Value, expected: &str) -> Result<ThumbnailData> {
    let desc = thumbnail_descriptor(root, project)
        .filter(|d| d.id == expected)
        .ok_or_else(|| StudioError::new("サムネイルが変わりました。画面を更新してください"))?;

    let data = if desc.source == "local" {
        let path = PathBuf::from(desc.path.as_deref().unwrap_or(""));
        let stamp = desc
            .stamp
            .as_ref()
            .ok_or_else(|| StudioError::new("サムネイルが変わりました"))?;
        let mut opts = OpenOptions::new();
        opts.read(true);
        #[cfg(unix)]
        {
            opts.custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK);
        }
        let mut file = opts.open(&path)?;
        let before = file.metadata()?;
        if !before.is_file()
            || before.len() != stamp.size
            || stat_mtime_ms(&before) != stamp.mtime_ms
            || stat_ino(&before) != stamp.ino
            || stat_dev(&before) != stamp.dev
        {
            return Err(StudioError::new("サムネイルが変わりました"));
        }
        let mut buf = vec![0u8; before.len() as usize];
        file.read_exact(&mut buf)
            .map_err(|_| StudioError::new("サムネイルを読み取れません"))?;
        let after = file.metadata()?;
        if after.len() != before.len() || stat_mtime_ms(&after) != stat_mtime_ms(&before) {
            return Err(StudioError::new("サムネイルが変わりました"));
        }
        buf
    } else {
        let vid = desc
            .video_id
            .as_deref()
            .ok_or_else(|| StudioError::new("YouTubeサムネイルを取得できません"))?;
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|_| StudioError::new("YouTubeサムネイルを取得できません"))?;
        let mut resp = client
            .get(format!("https://i.ytimg.com/vi/{vid}/mqdefault.jpg"))
            .send()
            .await
            .map_err(|_| StudioError::new("YouTubeサムネイルを取得できません"))?;
        if !resp.status().is_success() {
            return Err(StudioError::new("YouTubeサムネイルを取得できません"));
        }
        if resp.content_length().is_some_and(|n| n > LIMIT as u64) {
            return Err(StudioError::new("YouTubeサムネイルを取得できません"));
        }
        let mut buf = Vec::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|_| StudioError::new("YouTubeサムネイルを取得できません"))?
        {
            if buf.len() + chunk.len() > LIMIT {
                return Err(StudioError::new("サムネイルが大きすぎます"));
            }
            buf.extend_from_slice(&chunk);
        }
        buf
    };

    let mime = detect_mime(&data)?;
    Ok(ThumbnailData {
        id: desc.id,
        project: desc.project,
        mime,
        data,
    })
}
