use crate::completion::{completion_state, invalidate_completion};
use crate::delivery::{delivery_options, delivery_summary};
use crate::instructions::{PostInstructionOptions, post_instruction};
use crate::model::{artifact_path, load, project_of, project_of_mut, update};
use crate::playlist_routing::{apply_playlist_routing, read_playlist_routing};
use crate::youtube_feedback::playlist_posting_instruction;
use crate::{Result, StudioError, now_iso, relative_path, stat_mtime_ms};
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

pub fn html_identity(root: &Path, project: &Value) -> Result<Value> {
    let id = project.get("id").and_then(Value::as_str).unwrap_or("");
    let path = artifact_path(root, id, "movie", Some(project))?;
    let st = fs::symlink_metadata(&path)?;
    let base = fs::canonicalize(root)?;
    Ok(json!({
        "file": relative_path(&base, &path).to_string_lossy().into_owned(),
        "size": st.len(),
        "mtimeMs": stat_mtime_ms(&st),
        "ino": st.ino(),
    }))
}

pub fn same_html(a: Option<&Value>, b: Option<&Value>) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    ["file", "size", "mtimeMs", "ino"]
        .iter()
        .all(|k| a.get(*k).is_some() && a.get(*k) == b.get(*k))
}

pub fn record_html_review(root: &Path, id: &str, status: &str, note: &str) -> Result<Value> {
    if !matches!(status, "approved" | "changes" | "pending") {
        return Err(StudioError::new("HTMLレビュー結果が不正です"));
    }
    if note.chars().count() > 2000 {
        return Err(StudioError::new("レビューのメモは2000文字までです"));
    }
    update(root, |s| {
        let p = project_of_mut(s, id)?;
        let artifact = html_identity(root, p)?;
        let at = now_iso();
        let review = json!({
            "status": status,
            "note": note,
            "artifact": artifact,
            "at": at,
            "source": "human",
        });
        let pobj = p.as_object_mut().unwrap();
        pobj.insert("htmlReview".to_owned(), review.clone());
        pobj.insert("updatedAt".to_owned(), Value::String(at));
        Ok(review)
    })
}

pub fn request_manual_delivery(
    root: &Path,
    workspace_id: &str,
    id: &str,
    action: &str,
    input: &Value,
    request_id: &str,
    opts: PostInstructionOptions<'_>,
) -> Result<Value> {
    if !matches!(action, "record" | "upload") {
        return Err(StudioError::new("録画・アップロードの指示が不正です"));
    }
    invalidate_completion(root);
    let state = completion_state(root, &load(root)?)?;
    let mut p = project_of(&state, id)?.clone();
    let html = html_identity(root, &p)?;
    let routing = read_playlist_routing(root)?;
    apply_playlist_routing(&mut p, routing.as_ref());

    let review = if same_html(
        p.get("htmlReview").and_then(|h| h.get("artifact")),
        Some(&html),
    ) {
        p.get("htmlReview")
            .and_then(|h| h.get("status"))
            .and_then(Value::as_str)
            .unwrap_or("pending")
    } else {
        "pending"
    };

    let publication = if action == "upload" {
        let mut merged = input.clone();
        let vt = p
            .get("videoType")
            .and_then(Value::as_str)
            .unwrap_or("normal");
        if let Some(obj) = merged.as_object_mut() {
            obj.insert("videoType".to_owned(), Value::String(vt.to_owned()));
        }
        let del = delivery_options(Some(&merged), None)?;
        if del.publication.mode == "none" {
            return Err(StudioError::new("アップロード方法を選んでください"));
        }
        Some(del.publication)
    } else {
        None
    };

    let comp_video = p
        .get("completion")
        .and_then(|c| c.get("video"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if action == "upload" && !matches!(comp_video, "created" | "missing") {
        return Err(StudioError::new(
            "動画ファイルの状態を確認できません。保存先とファイル状態を確認してください",
        ));
    }

    let needs_recording = action == "upload" && comp_video == "missing";
    let html_file = html.get("file").and_then(Value::as_str).unwrap_or("");
    let review_note = p
        .get("htmlReview")
        .and_then(|h| h.get("note"))
        .and_then(Value::as_str)
        .unwrap_or("");

    let body = if action == "record" {
        "youtube-upload skillの録画手順で、このHTMLを音声・字幕入りWebMにしてください。今回は録画だけを行い、アップロードしないでください。".to_owned()
    } else {
        let pub_val = serde_json::to_value(publication.as_ref().unwrap())?;
        let method = delivery_summary(&json!({
            "videoType": p.get("videoType"),
            "publication": pub_val,
        }));
        let comp_file = p
            .get("completion")
            .and_then(|c| c.get("file"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let step = if needs_recording {
            "動画ファイル: 未作成。対象HTMLをyoutube-upload skillの録画手順で音声・字幕入りWebMにしてから、その動画をアップロードしてください。".to_owned()
        } else {
            format!("既存動画: {}", json!(comp_file))
        };
        let target_desc = if needs_recording {
            "作成した動画"
        } else {
            "既存動画"
        };
        let no_regen = if needs_recording {
            "HTMLの再生成は行わず、録画してから投稿してください。"
        } else {
            "HTMLの再生成や再録画は行わず、必要なら理由を報告してください。"
        };
        format!(
            "{step}\nアップロード方法: {} {}\n公開設定: {pub_val}\nyoutube-upload skillの手順で{target_desc}を指定方法でアップロードしてください。今回の指示をこの投稿の明示許可とします。{no_regen}予約日時が実行時に過去なら投稿を止め、日時の再指定を求めてください。公開範囲と予約時刻を確認してください。{}",
            method.publication,
            method.time,
            playlist_posting_instruction(root, &p),
        )
    };

    let action_ja = if action == "record" {
        "録画"
    } else {
        "YouTubeアップロード"
    };
    let instruction = format!(
        "利用者による手動の{action_ja}指示です。この既存制作に対して実行してください。\nHTML: {}\nHTMLの人間レビュー: {review}（{review_note}）\n対象HTMLの識別情報: {html}\n{body}\n稼働中の制作、重処理の排他制御、投稿上限による停止を維持してください。停止中なら待機理由を報告し、制限を回避しないでください。元の台本・音声・HTMLやレビュー記録を変更せず、実行前に対象HTMLが上の識別情報から変更されていないか確認してください。変更されていれば停止して報告してください。出力ファイルと投稿レシート・URLを既存制作へ記録し、完了を報告してください。",
        json!(html_file)
    );

    let result = post_instruction(
        root,
        workspace_id.to_owned(),
        id,
        &instruction,
        request_id,
        opts,
    )?;
    if matches!(
        result.get("status").and_then(Value::as_str),
        Some("sent" | "delegated")
    ) {
        let pub_val = publication.as_ref().map(serde_json::to_value).transpose()?;
        update(root, |s| {
            let q = project_of_mut(s, id)?;
            let mut md = json!({
                "action": action,
                "requestId": request_id,
                "status": result.get("status"),
                "at": result.get("at"),
            });
            if let Some(pv) = pub_val {
                md.as_object_mut()
                    .unwrap()
                    .insert("publication".to_owned(), pv);
            }
            q.as_object_mut()
                .unwrap()
                .insert("manualDelivery".to_owned(), md);
            Ok(())
        })?;
    }
    Ok(result)
}
