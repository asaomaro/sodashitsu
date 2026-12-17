use crate::delivery::delivery_summary;
use crate::model::{STAGES, artifact_name, metadata_dir, project_dir, project_of_mut, update};
use crate::playlist_routing::{apply_playlist_routing, read_playlist_routing};
use crate::series::{MV_STAGE_NAMES, is_mv};
use crate::youtube_feedback::playlist_posting_instruction;
use crate::{Result, studio_exe_path, write_atomic};
use serde_json::{Map, Value, json};
use std::path::Path;

pub fn write_task(root: &Path, id: &str) -> Result<String> {
    update(root, |state| {
        let routing = read_playlist_routing(root)?;
        let skill_dir = state
            .get("skillDir")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let req_text = {
            let p_req = state
                .get("projects")
                .and_then(Value::as_array)
                .and_then(|arr| {
                    arr.iter()
                        .find(|p| p.get("id").and_then(Value::as_str) == Some(id))
                })
                .and_then(|p| p.get("requestId"))
                .and_then(Value::as_str)
                .map(ToOwned::to_owned);
            p_req
                .and_then(|rid| {
                    state
                        .get("requests")
                        .and_then(Value::as_array)
                        .and_then(|reqs| {
                            reqs.iter()
                                .find(|r| r.get("id").and_then(Value::as_str) == Some(&rid))
                        })
                        .and_then(|r| r.get("text"))
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned)
                })
                .unwrap_or_default()
        };

        let p = project_of_mut(state, id)?;
        apply_playlist_routing(p, routing.as_ref());
        let studio = studio_exe_path();
        let work = project_dir(root, id, Some(p))?;
        let work_str = work.to_string_lossy().into_owned();
        let root_str = root.to_string_lossy().into_owned();
        let delivery = delivery_summary(p);

        let task = if is_mv(p) {
            mv_task(root, p, &work_str, &studio, &req_text, &delivery)?
        } else {
            let outputs: Vec<String> = [
                "facts",
                "outline",
                "script",
                "movie",
                "timeline",
                "qa",
                "description",
                "thumbnail",
            ]
            .iter()
            .map(|k| {
                Ok(work
                    .join(artifact_name(p, k)?)
                    .to_string_lossy()
                    .into_owned())
            })
            .collect::<Result<Vec<_>>>()?;

            let format = if p.get("videoType").and_then(Value::as_str) == Some("short") {
                "short"
            } else {
                "normal"
            };
            let mut posting =
                "公開・アップロードは依頼原文の明示指示に従い、未指定ならHTMLまでで止める。"
                    .to_owned();
            if p.get("deliveryExplicit").and_then(Value::as_bool) == Some(true) {
                let mode = p
                    .get("publication")
                    .and_then(|pub_| pub_.get("mode"))
                    .and_then(Value::as_str)
                    .unwrap_or("none");
                if mode == "none" {
                    posting = "利用者の投稿設定は「投稿しない」。HTMLまで納品し、録画・アップロードしない。".to_owned();
                } else {
                    let privacy = if mode == "scheduled" { "private" } else { mode };
                    let skill_path = Path::new(&skill_dir);
                    let uploader = skill_path
                        .join("../youtube-upload/upload.py")
                        .to_string_lossy()
                        .into_owned();
                    let recorder = skill_path
                        .join("../youtube-upload/record.py")
                        .to_string_lossy()
                        .into_owned();
                    let prefix = p
                        .get("artifactPrefix")
                        .and_then(Value::as_str)
                        .unwrap_or("video");
                    let video = work
                        .join(format!("{prefix}.webm"))
                        .to_string_lossy()
                        .into_owned();
                    let script_file = work
                        .join(artifact_name(p, "script")?)
                        .to_string_lossy()
                        .into_owned();
                    let movie_file = work
                        .join(artifact_name(p, "movie")?)
                        .to_string_lossy()
                        .into_owned();
                    let mut args = vec![
                        "python3".to_owned(),
                        uploader,
                        "upload".to_owned(),
                        video.clone(),
                        "--script".to_owned(),
                        script_file,
                        "--privacy".to_owned(),
                        privacy.to_owned(),
                    ];
                    if matches!(mode, "public" | "scheduled") {
                        args.push("--allow-public".to_owned());
                    }
                    if mode == "scheduled"
                        && let Some(pa) = p
                            .get("publication")
                            .and_then(|pub_| pub_.get("publishAt"))
                            .and_then(Value::as_str)
                    {
                        args.push("--publish-at".to_owned());
                        args.push(pa.to_owned());
                    }
                    let rec_args = json!(["python3", recorder, movie_file, "--out", video]);
                    posting = format!(
                        "利用者がこの動画の完成後投稿を指定: {} {}。完成・検査・公開準備後、youtube-uploadで録画し指定範囲へ投稿する。通常動画の公開を選んだ場合も、この動画への明示指定として扱う。\n録画の引数(JSON): {}\n投稿プレビュー引数(JSON): {}。実投稿は同じ引数に --yes を付ける。予約時刻が完成時に過去になっていれば止めて日時の再指定を求め、即時公開や時刻の変更をしない。送信結果の公開範囲・予約時刻・URLを確認し制作フォルダへ記録して報告する。",
                        delivery.publication,
                        delivery.time,
                        rec_args,
                        json!(args)
                    );
                }
            }

            let title = p.get("title").and_then(Value::as_str).unwrap_or("");
            let theme = p.get("theme").and_then(Value::as_str).unwrap_or("");
            let series = p
                .get("series")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("既存指定に従う");
            let skill_doc = if skill_dir.is_empty() {
                "利用者が指定する yukkuri-kaisetsu の SKILL.md".to_owned()
            } else {
                Path::new(&skill_dir)
                    .join("SKILL.md")
                    .to_string_lossy()
                    .into_owned()
            };
            let stage_cmd = json!([studio, "stage", "--workspace", root_str, "--project", id]);
            let finish_cmd = json!([
                studio,
                "finish",
                "--workspace",
                root_str,
                "--project",
                id,
                "--note",
                "成果物と検査結果の要約"
            ]);
            format!(
                "# {title}\n\nテーマ: {theme}\nシリーズ: {series}\n動画種別: {}。台本formatは {format}。ショートは縦長のショート用プリセットで制作し、尺・縦横比を確認する。\n完成後の投稿: {} {}\n依頼原文: {}\n\n{skill_doc} を読み、音声は操舵室の常駐CLI（soda-cli）を使い、HTTPコンテナや新規serveは使わない。調査・出典、構成、台本、読み、音声、動画、QA、公開準備の順に進める。長さが未指定なら先に分数を決めない。{posting}{}シリーズ設定を確認しキャラクターに合う台本を書く。機械検査で検証できることは機械検査にし、同じ検査を理由なく繰り返さない。\n\n制作フォルダ: {work_str}。作業前にこのフォルダへ移動する。PJのAGENTS.mdと既存ファイルを確認し、既存の構成・素材を使う。\n成果物の保存先（JSON配列）: {}。\n\n工程ごとに次の引数で進捗を更新する（JSON配列の各要素が1引数）。\n{stage_cmd}\n残りの引数: --stage <工程> --status working|review|done|failed --note <説明>。\n\n動画完成（または指定納品条件まで完了）したら次の引数で担当完了を記録し、監督へ短く報告する。\n{finish_cmd}\n監督のメインタブとパネルは閉じない。別動画のタブを作らない。再利用しない自分の作業ペインは監督へ終了を報告してから監督に閉じてもらう。\n",
                delivery.video_type,
                delivery.publication,
                delivery.time,
                json!(req_text),
                playlist_posting_instruction(root, p),
                json!(outputs),
            )
        };

        let dir = metadata_dir(root, id)?;
        write_atomic(&dir.join("task.md"), task.as_bytes())?;
        Ok(format!(".yukkuri-studio/projects/{id}/task.md"))
    })
}

fn mv_task(
    root: &Path,
    p: &Value,
    work: &str,
    studio: &str,
    original: &str,
    delivery: &crate::delivery::DeliverySummary,
) -> Result<String> {
    let root_str = root.to_string_lossy();
    let title = p.get("title").and_then(Value::as_str).unwrap_or("");
    let theme = p.get("theme").and_then(Value::as_str).unwrap_or("");
    let id = p.get("id").and_then(Value::as_str).unwrap_or("");
    let posting = if p.get("deliveryExplicit").and_then(Value::as_bool) == Some(true) {
        let mode = p
            .get("publication")
            .and_then(|pub_| pub_.get("mode"))
            .and_then(Value::as_str)
            .unwrap_or("none");
        if mode == "none" {
            "投稿しない。HTMLまで納品し、録画・アップロードしない。".to_owned()
        } else {
            format!(
                "完成・検査後の投稿指定: {} {}。設定JSON: {}。youtube-uploadのMV用手順で採用媒体を確認してから進める。予約日時が過去なら即時公開せず再指定を求める。",
                delivery.publication,
                delivery.time,
                p.get("publication").unwrap_or(&Value::Null)
            )
        }
    } else {
        "録画・投稿は依頼原文の明示指示がある場合のみ。未指定ならHTMLまで。".to_owned()
    };
    let short_clause = if p.get("videoType").and_then(Value::as_str) == Some("short") {
        format!(
            "{}に従い、指定フレーズと表示開始を確認し、フレーズ途中から始めない。採用WAVからサンプル単位で切り出し、全PCM一致・区間・符号化後True Peakを記録する。",
            root.join("docs/MV_SHORTS.md").display()
        )
    } else {
        "実尺・原曲時計を使い、歌唱時刻と表示開始・保持・消去を別管理する。".to_owned()
    };
    let movie_name = artifact_name(p, "movie")?;
    let adopted = p
        .get("artifactFiles")
        .and_then(|f| f.get("movie"))
        .and_then(Value::as_str)
        .unwrap_or("未指定");

    let mut stage_map = Map::new();
    for (k, v) in STAGES.iter().zip(MV_STAGE_NAMES.iter()) {
        stage_map.insert((*k).to_owned(), Value::String((*v).to_owned()));
    }
    let stage_cmd = json!([
        studio,
        "stage",
        "--workspace",
        root_str.as_ref(),
        "--project",
        id
    ]);
    let finish_cmd = json!([
        studio,
        "finish",
        "--workspace",
        root_str.as_ref(),
        "--project",
        id,
        "--note",
        "MV成果物と検査結果の要約"
    ]);

    Ok(format!(
        "# {title}\n\nシリーズ: mv（MV）\nテーマ: {theme}\n動画種別: {}\n依頼原文: {}\n制作フォルダ: {work}。PJのAGENTS.mdと既存ファイルを先に確認する。\n\n{}、{}、{}を使う。曲ごとに画風・演出・歌詞表示を設計し、過去作の固定構成や人物・presetを流用しない。掛け合い台本・読み確認・VOICEVOX音声合成を要求しない。\n支給原曲・時刻付き歌詞raw/SRT・表示訂正・採用画像と生成記録を保存する。原曲と採用マスターを区別しSHAで固定する。支給・採用済みBandLab mastering.wavには追加ゲイン0dB。{}に従い、既存音源を無断で再加工しない。\n{short_clause}\n制作フォルダの{movie_name}またはindex.htmlを使う。既存の採用版: {}。既存版を上書き・再生成する前に依頼範囲を確認する。\n検査は現HTML SHAと範囲を記録し、機械検査・動きの自然さ・区間演出/つながりを別判定する。実聴・連続視聴していない観点を合格にしない。\n{posting}{}既存の投稿レシートとvideoIdを照合し、投稿済み作品を再送しない。楽曲配信の登録・再送や既存投稿の変更は別の明示指示がある場合のみ。\n\n工程キー（共通台帳のキーを維持）: {}\n進捗更新の引数(JSON): {stage_cmd}\n残り: --stage <工程キー> --status working|review|done|failed --note <説明>\n指定納品条件を満たしたら担当完了を記録: {finish_cmd}\n監督のメインタブ・パネルは保持し、別動画のタブを作らない。\n",
        delivery.video_type,
        json!(original),
        root.join("docs/MV_PRODUCTION.md").display(),
        root.join("docs/MV_CHECKLIST.md").display(),
        root.join("docs/briefs/series/mv.md").display(),
        root.join("docs/AUDIO_MASTERING.md").display(),
        json!(adopted),
        playlist_posting_instruction(root, p),
        Value::Object(stage_map),
    ))
}
