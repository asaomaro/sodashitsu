use crate::youtube_feedback::membership_token;
use crate::{escape_html as esc, format_jst, parse_iso_ms};
use serde_json::Value;
use std::collections::HashMap;
use uuid::Uuid;

fn format_commas(digits: &str) -> String {
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    let len = digits.len();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn fmt_number(val: Option<&Value>) -> String {
    match val {
        Some(Value::String(s)) if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) => {
            format_commas(s)
        }
        Some(Value::Number(n)) => {
            if let Some(u) = n.as_u64() {
                format_commas(&u.to_string())
            } else if let Some(f) = n.as_f64()
                && f.is_finite()
                && f >= 0.0
            {
                format_commas(&(f as u64).to_string())
            } else {
                "未取得・非表示".to_owned()
            }
        }
        _ => "未取得・非表示".to_owned(),
    }
}

fn fmt_date(val: Option<&str>) -> String {
    match val.filter(|s| !s.is_empty()) {
        None => "未取得".to_owned(),
        Some(s) => format_jst(s).unwrap_or_else(|| "日時不明".to_owned()),
    }
}

fn status_label(status: &str) -> &str {
    match status {
        "sending" => "送信中",
        "sent" => "送信済み",
        "attention" => "送信結果が不明（再送停止）",
        "failed" => "送信前に失敗",
        "partial-confirmed" => "一部反映・現在の所属を再確認済み",
        other => other,
    }
}

fn has_placeholder_brackets(text: &str) -> bool {
    if let Some(open) = text.find('［') {
        text[open + '［'.len_utf8()..].contains('］')
    } else {
        false
    }
}

pub fn youtube_metrics<'a>(y: Option<&'a Value>) -> Option<&'a Value> {
    let y = y?;
    let m = y.get("metrics").filter(|v| v.is_object());
    let s = y.get("snapshot").filter(|v| v.is_object());
    match (m, s) {
        (Some(mv), None) => Some(mv),
        (Some(mv), Some(sv)) => {
            let ma = mv
                .get("checkedAt")
                .and_then(Value::as_str)
                .and_then(parse_iso_ms)
                .unwrap_or(i64::MIN);
            let sa = sv
                .get("checkedAt")
                .and_then(Value::as_str)
                .and_then(parse_iso_ms)
                .unwrap_or(i64::MIN);
            if ma >= sa { Some(mv) } else { Some(sv) }
        }
        (None, Some(sv)) => Some(sv),
        (None, None) => None,
    }
}

pub fn playlist_membership_text(y: Option<&Value>) -> String {
    let Some(y) = y.filter(|v| v.get("status").and_then(Value::as_str) == Some("linked")) else {
        return "YouTube未紐付け".to_owned();
    };
    let Some(m) = y.get("memberships").filter(|v| v.is_object()) else {
        return "未取得".to_owned();
    };
    let playlists = m
        .get("playlists")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let names: Vec<&str> = playlists
        .iter()
        .filter(|p| p.get("membership").and_then(Value::as_str) == Some("member"))
        .filter_map(|p| p.get("title").and_then(Value::as_str))
        .collect();
    let uncertain = m.get("partial").and_then(Value::as_bool) == Some(true)
        || playlists
            .iter()
            .any(|p| p.get("membership").and_then(Value::as_str) == Some("unknown"));
    let base = if !names.is_empty() {
        names.join("、")
    } else if uncertain {
        "取得範囲内に登録なし".to_owned()
    } else {
        "登録なし（確認済み）".to_owned()
    };
    if uncertain {
        format!("{base}・一部未確認")
    } else {
        base
    }
}

pub fn youtube_summary(p: &Value) -> String {
    let y = p.get("youtube");
    let m = youtube_metrics(y);
    let members = y.and_then(|v| v.get("memberships"));
    let stats = m.and_then(|v| v.get("statistics"));
    let unavail = if m.and_then(|v| v.get("available")).and_then(Value::as_bool) == Some(false) {
        " · 取得不可・要確認"
    } else {
        ""
    };
    format!(
        "<section class=\"youtube-summary\" aria-label=\"YouTubeの集計と所属\"><div><strong>所属プレイリスト</strong><p>{}</p><small>所属確認: {}</small></div><dl class=\"youtube-counts\"><div><dt>再生数</dt><dd>{}</dd></div><div><dt>コメント数</dt><dd>{}</dd></div><div><dt>イイネ数</dt><dd>{}</dd></div></dl><small>集計確認: {}{unavail}</small></section>",
        esc(&playlist_membership_text(y)),
        esc(&fmt_date(
            members
                .and_then(|v| v.get("checkedAt"))
                .and_then(Value::as_str)
        )),
        fmt_number(stats.and_then(|s| s.get("viewCount"))),
        fmt_number(stats.and_then(|s| s.get("commentCount"))),
        fmt_number(stats.and_then(|s| s.get("likeCount"))),
        esc(&fmt_date(
            m.and_then(|v| v.get("checkedAt")).and_then(Value::as_str)
        )),
    )
}

pub fn youtube_table_cells(p: &Value) -> String {
    let y = p.get("youtube");
    let m = youtube_metrics(y);
    let stats = m.and_then(|v| v.get("statistics"));
    let mem_at = esc(&fmt_date(
        y.and_then(|v| v.get("memberships"))
            .and_then(|v| v.get("checkedAt"))
            .and_then(Value::as_str),
    ));
    let met_at = esc(&fmt_date(
        m.and_then(|v| v.get("checkedAt")).and_then(Value::as_str),
    ));
    format!(
        "<td class=\"youtube-memberships\" title=\"所属確認: {mem_at}\">{}</td><td title=\"集計確認: {met_at}\">{}</td><td title=\"集計確認: {met_at}\">{}</td><td title=\"集計確認: {met_at}\">{}</td>",
        esc(&playlist_membership_text(y)),
        fmt_number(stats.and_then(|s| s.get("viewCount"))),
        fmt_number(stats.and_then(|s| s.get("commentCount"))),
        fmt_number(stats.and_then(|s| s.get("likeCount"))),
    )
}

pub fn thumbnail_ui(p: &Value, detail: bool) -> String {
    let title = p.get("title").and_then(Value::as_str).unwrap_or("");
    let pid = p.get("id").and_then(Value::as_str).unwrap_or("");
    let detail_cls = if detail { " detail-thumbnail" } else { "" };
    if let Some(tid) = p
        .get("thumbnail")
        .and_then(|t| t.get("id"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        format!(
            "<img class=\"video-thumbnail{detail_cls}\" data-studio-thumbnail=\"{}\" data-thumbnail-project=\"{}\" src=\"data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7\" alt=\"{}のサムネイル\" loading=\"lazy\">",
            esc(tid),
            esc(pid),
            esc(title)
        )
    } else {
        format!(
            "<div class=\"video-thumbnail thumbnail-placeholder{detail_cls}\" role=\"img\" aria-label=\"サムネイル未作成・未取得\">サムネイル<br>未作成・未取得</div>"
        )
    }
}

pub fn youtube_ui(p: &Value, lists: &Value, page: usize, task_supported: bool) -> String {
    let pid = p.get("id").and_then(Value::as_str).unwrap_or("");
    let p_title = p.get("title").and_then(Value::as_str).unwrap_or("");
    let y = p.get("youtube");
    let vid = y.and_then(|v| v.get("videoId")).and_then(Value::as_str);
    let hidden = format!(
        "<input type=\"hidden\" name=\"project\" value=\"{}\"><input type=\"hidden\" name=\"expectedVideoId\" value=\"{}\">",
        esc(pid),
        esc(vid.unwrap_or(""))
    );
    let make_form = |action: &str, label: &str, extra: &str, disabled: bool, key: &str| {
        format!(
            "<form data-soda-action=\"{action}\" data-form-key=\"{}\">{hidden}{extra}<button{}>{label}</button></form>",
            esc(key),
            if disabled { " disabled" } else { "" }
        )
    };

    let mut html =
        String::from("<section class=\"card youtube-panel\"><h3>YouTubeの視聴情報・コメント</h3>");
    let linked = y.and_then(|v| v.get("status")).and_then(Value::as_str) == Some("linked");
    if !linked {
        let msg = y
            .and_then(|v| v.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("YouTube情報は未取得です");
        html.push_str(&format!(
            "<p>{}</p><small>投稿レシートのある動画が対象です。</small>",
            esc(msg)
        ));
    } else {
        let yv = y.unwrap();
        let vid_str = vid.unwrap_or("");
        let snap_title = yv
            .get("snapshot")
            .and_then(|s| s.get("title"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(p_title);
        html.push_str(&format!(
            "<p>対象: <a href=\"https://www.youtube.com/watch?v={}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a> · {}</p>",
            esc(vid_str),
            esc(snap_title),
            esc(vid_str)
        ));
        if yv.get("receiptState").and_then(Value::as_str) == Some("stale") {
            html.push_str("<p>現在の録画と投稿レシートは不一致です。以下はレシートが示すYouTube動画の情報です。</p>");
        }
        html.push_str(&make_form(
            "youtube-refresh",
            "視聴情報・コメントを取得・更新",
            "",
            false,
            "",
        ));
        if let Some(fetch) = yv.get("fetch") {
            match fetch.get("status").and_then(Value::as_str) {
                Some("failed") => html.push_str(&format!(
                    "<p role=\"alert\">取得失敗: {}。保存済み情報は取得日時時点のものです。</p>",
                    esc(fetch.get("error").and_then(Value::as_str).unwrap_or(""))
                )),
                Some("fetching") => {
                    html.push_str("<p role=\"status\">YouTube情報を取得中です。</p>");
                }
                _ => {}
            }
        }

        if let Some(s) = yv.get("snapshot").filter(|v| v.is_object()) {
            let stats = s.get("statistics");
            let can_reply = s.get("canReply").and_then(Value::as_bool) == Some(true);
            html.push_str(&format!(
                "<p>取得日時: {}</p><dl class=\"youtube-counts\"><div><dt>視聴回数</dt><dd>{}</dd></div><div><dt>高評価数</dt><dd>{}</dd></div><div><dt>コメント数</dt><dd>{}</dd></div></dl><p>{}</p>",
                esc(&fmt_date(s.get("checkedAt").and_then(Value::as_str))),
                fmt_number(stats.and_then(|x| x.get("viewCount"))),
                fmt_number(stats.and_then(|x| x.get("likeCount"))),
                fmt_number(stats.and_then(|x| x.get("commentCount"))),
                if can_reply {
                    "認可済みの所有チャンネルから返信できます。"
                } else {
                    "返信権限または動画の所有チャンネルを確認できません。返信には youtube.force-ssl 権限が必要です。"
                }
            ));
            if let Some(cerr) = s
                .get("commentsError")
                .and_then(Value::as_str)
                .filter(|x| !x.is_empty())
            {
                html.push_str(&format!(
                    "<p role=\"alert\">コメント取得: {}</p>",
                    esc(cerr)
                ));
            }
            let comments = s
                .get("comments")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let next_tok = s.get("nextPageToken").and_then(Value::as_str).unwrap_or("");
            let tail_note = if !next_tok.is_empty() {
                "続きがあります。"
            } else if s
                .get("commentsError")
                .and_then(Value::as_str)
                .is_some_and(|x| !x.is_empty())
            {
                "コメント全体の取得は未確認です。"
            } else {
                "取得可能なページの末尾です。非表示・保留中などのコメントを網羅するものではありません。"
            };
            html.push_str(&format!(
                "<p>取得済みの親コメント: {}件（新しい順・1ページ50件）。{tail_note}</p>",
                comments.len()
            ));
            let pages = comments.len().div_ceil(10).max(1);
            let current = page.clamp(1, pages);
            html.push_str(&format!(
                "<nav aria-label=\"保存済みコメントの表示\"><button type=\"button\" data-soda-action=\"youtube-comments-page\" data-soda-value=\"{}\"{}>前の10件を表示</button> {current} / {pages} <button type=\"button\" data-soda-action=\"youtube-comments-page\" data-soda-value=\"{}\"{}>次の10件を表示</button></nav>",
                current.saturating_sub(1),
                if current <= 1 { " disabled" } else { "" },
                current + 1,
                if current >= pages { " disabled" } else { "" },
            ));

            let drafts = yv.get("drafts").and_then(Value::as_object);
            let replies_map = yv.get("replies").and_then(Value::as_object);
            let busy_any = replies_map.is_some_and(|m| {
                m.values().any(|r| {
                    matches!(
                        r.get("status").and_then(Value::as_str),
                        Some("sending" | "attention")
                    )
                })
            });

            let start = (current - 1) * 10;
            let end = (start + 10).min(comments.len());
            for c in &comments[start..end] {
                let cid = c.get("id").and_then(Value::as_str).unwrap_or("");
                let ctext = c.get("text").and_then(Value::as_str).unwrap_or("");
                let ctext_trunc: String = ctext.chars().take(10_000).collect();
                let d = drafts.and_then(|m| m.get(cid));
                let rows: Vec<&Value> = replies_map
                    .map(|m| {
                        m.values()
                            .filter(|r| r.get("commentId").and_then(Value::as_str) == Some(cid))
                            .collect()
                    })
                    .unwrap_or_default();

                html.push_str(&format!(
                    "<article class=\"card youtube-comment\"><p><strong>{}</strong> · {} · 高評価 {}</p><pre class=\"youtube-text\">{}</pre>{}<small>コメントID: {} · 更新: {}</small>",
                    esc(c.get("author").and_then(Value::as_str).unwrap_or("")),
                    esc(&fmt_date(c.get("publishedAt").and_then(Value::as_str))),
                    fmt_number(c.get("likeCount")),
                    esc(&ctext_trunc),
                    if ctext.chars().count() > 10_000 {
                        "<p>長い本文は一部のみ表示しています。続きはYouTubeで確認してください。</p>"
                    } else {
                        ""
                    },
                    esc(cid),
                    esc(&fmt_date(c.get("updatedAt").and_then(Value::as_str))),
                ));

                let creplies = c
                    .get("replies")
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let mut rep_html = String::new();
                for r in creplies.iter().take(5) {
                    let rt = r.get("text").and_then(Value::as_str).unwrap_or("");
                    let rt_trunc: String = rt.chars().take(3000).collect();
                    rep_html.push_str(&format!(
                        "<p><strong>{}</strong> · {}</p><pre class=\"youtube-text\">{}</pre>{}",
                        esc(r.get("author").and_then(Value::as_str).unwrap_or("")),
                        esc(&fmt_date(r.get("publishedAt").and_then(Value::as_str))),
                        esc(&rt_trunc),
                        if rt.chars().count() > 3000 {
                            "<small>返信本文は一部のみ表示しています。</small>"
                        } else {
                            ""
                        }
                    ));
                }
                let reply_count = c.get("replyCount").and_then(Value::as_u64).unwrap_or(0) as usize;
                let partial_note = if c.get("repliesPartial").and_then(Value::as_bool) == Some(true)
                    || creplies.len() > 5
                    || reply_count > creplies.len()
                {
                    "<p>返信は一部のみ取得しています。</p>"
                } else {
                    ""
                };
                html.push_str(&format!(
                    "<details data-studio-details-key=\"youtube-replies-{}\"><summary>返信 {}件</summary>{rep_html}{partial_note}{}</details>",
                    esc(cid),
                    fmt_number(c.get("replyCount")),
                    make_form(
                        "youtube-replies",
                        "返信・送信結果を取得して再確認",
                        &format!("<input type=\"hidden\" name=\"commentId\" value=\"{}\">", esc(cid)),
                        false,
                        cid,
                    )
                ));

                html.push_str(&make_form(
                    "youtube-draft-request",
                    "担当へ具体的な返信案の作成を依頼",
                    &format!(
                        "<input type=\"hidden\" name=\"commentId\" value=\"{}\"><input type=\"hidden\" name=\"requestId\" value=\"{}\">",
                        esc(cid),
                        Uuid::new_v4()
                    ),
                    !task_supported,
                    cid,
                ));
                if let Some(dr) = yv.get("draftRequests").and_then(|m| m.get(cid)) {
                    let dst = dr.get("status").and_then(Value::as_str).unwrap_or("");
                    let dlabel = match dst {
                        "sent" => "担当へ依頼済み",
                        "delegated" => "監督へ依頼済み",
                        "completed" => "案を保存済み・利用者の確認待ち",
                        "failed" => "依頼失敗",
                        "attention" => "受信状況の確認が必要",
                        other => other,
                    };
                    html.push_str(&format!("<p>返信案の作成依頼: {}</p>", esc(dlabel)));
                }
                html.push_str(&make_form(
                    "youtube-draft-generate",
                    "返信案のたたき台を作成",
                    &format!(
                        "<input type=\"hidden\" name=\"commentId\" value=\"{}\">",
                        esc(cid)
                    ),
                    false,
                    cid,
                ));
                let dtext = d
                    .and_then(|x| x.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                html.push_str(&format!(
                    "<form data-soda-action=\"youtube-draft-save\" data-form-key=\"{}\">{hidden}<input type=\"hidden\" name=\"commentId\" value=\"{}\"><label>返信案（編集して保存）<textarea name=\"text\" maxlength=\"5000\" required rows=\"4\">{}</textarea></label><button>返信案を保存</button></form><small>たたき台は定型文です。事実の回答を自動生成しません。確認した内容へ編集してください。保存だけでは送信しません。</small>",
                    esc(cid),
                    esc(cid),
                    esc(dtext)
                ));

                if let Some(dv) = d {
                    let d_source = dv.get("source").and_then(Value::as_str).unwrap_or("");
                    let d_hash = dv.get("hash").and_then(Value::as_str).unwrap_or("");
                    let already_sent = rows.iter().any(|r| {
                        r.get("status").and_then(Value::as_str) == Some("sent")
                            && r.get("text").and_then(Value::as_str) == Some(dtext)
                    });
                    let disabled = !can_reply
                        || busy_any
                        || already_sent
                        || d_source != "human"
                        || has_placeholder_brackets(dtext);
                    html.push_str(&format!(
                        "<details data-studio-details-key=\"youtube-send-{}\"><summary>保存した返信内容と送信指示</summary><pre class=\"youtube-text\">{}</pre>{}{}{}<small>このボタンで上記の保存済み本文を対象コメントへ実際に送信します。</small></details>",
                        esc(cid),
                        esc(dtext),
                        if d_source == "assistant" {
                            "<p>担当が作成した案です。内容を確認・編集して「返信案を保存」を押すまで送信できません。</p>"
                        } else {
                            ""
                        },
                        make_form(
                            "youtube-reply",
                            "この内容で返信を指示（YouTubeへ送信）",
                            &format!(
                                "<input type=\"hidden\" name=\"commentId\" value=\"{}\"><input type=\"hidden\" name=\"draftHash\" value=\"{}\">",
                                esc(cid),
                                esc(d_hash)
                            ),
                            disabled,
                            cid,
                        ),
                        if already_sent {
                            "<p>同じ内容を送信済みのため再送しません。</p>"
                        } else {
                            ""
                        }
                    ));
                }

                for r in rows {
                    let rst = r.get("status").and_then(Value::as_str).unwrap_or("");
                    let link = r
                        .get("replyId")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(|rid| {
                            format!(
                                " · <a href=\"https://www.youtube.com/watch?v={}&amp;lc={}\" target=\"_blank\" rel=\"noopener noreferrer\">返信を開く</a>",
                                esc(vid_str),
                                esc(rid)
                            )
                        })
                        .unwrap_or_default();
                    html.push_str(&format!(
                        "<p role=\"status\">返信指示: {} · {}{link} {}</p>",
                        esc(status_label(rst)),
                        esc(&fmt_date(r.get("at").and_then(Value::as_str))),
                        esc(r.get("error").and_then(Value::as_str).unwrap_or(""))
                    ));
                }
                html.push_str("</article>");
            }

            if !next_tok.is_empty() && comments.len() < 500 {
                html.push_str(&make_form(
                    "youtube-refresh",
                    "次のコメント50件を取得",
                    &format!(
                        "<input type=\"hidden\" name=\"pageToken\" value=\"{}\">",
                        esc(next_tok)
                    ),
                    false,
                    "next",
                ));
            }
            if !next_tok.is_empty() && comments.len() >= 500 {
                html.push_str(
                    "<p>この画面の取得上限500件です。続きはYouTube Studioで確認してください。</p>",
                );
            }
        } else {
            html.push_str("<p>未取得です。画面を開くだけではAPIへ接続しません。</p>");
        }
    }

    html.push_str(
        "</section><section class=\"card youtube-panel\"><h3>プレイリストの登録先・追加先</h3>",
    );
    if let Some(err) = lists
        .get("error")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        html.push_str(&format!(
            "<p role=\"alert\">{}。登録状況は未確認です。</p>",
            esc(err)
        ));
    }
    html.push_str("<form data-soda-action=\"playlists-refresh\"><button>自分のプレイリスト一覧を取得・更新</button></form>");
    if let Some(note) = lists
        .get("verificationNote")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        html.push_str(&format!("<p role=\"status\">{}</p>", esc(note)));
    }
    if let Some(ca) = lists
        .get("checkedAt")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        html.push_str(&format!(
            "<p>プレイリスト一覧の取得: {}{}</p>",
            esc(&fmt_date(Some(ca))),
            if lists.get("partial").and_then(Value::as_bool) == Some(true) {
                " · 一部のみ（100件の上限）"
            } else {
                ""
            }
        ));
    }

    let known_lists = lists
        .get("playlists")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let targets = p
        .get("youtubePlaylists")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let mut merged: Vec<&Value> = known_lists.iter().collect();
    for t in targets {
        let tid = t.get("id").and_then(Value::as_str);
        if !known_lists
            .iter()
            .any(|l| l.get("id").and_then(Value::as_str) == tid)
        {
            merged.push(t);
        }
    }
    let checkboxes: String = merged
        .iter()
        .map(|l| {
            let lid = l.get("id").and_then(Value::as_str).unwrap_or("");
            let ltitle = l.get("title").and_then(Value::as_str).unwrap_or("");
            let checked = targets
                .iter()
                .any(|t| t.get("id").and_then(Value::as_str) == Some(lid));
            format!(
                "<label class=\"youtube-check\"><input type=\"checkbox\" name=\"playlistIds\" value=\"{}\"{}>{}</label>",
                esc(lid),
                if checked { " checked" } else { "" },
                esc(ltitle)
            )
        })
        .collect();
    html.push_str(&format!(
        "<form data-soda-action=\"playlist-targets\" data-form-key=\"{}\"><input type=\"hidden\" name=\"project\" value=\"{}\"><fieldset><legend>投稿後に追加するプレイリスト（複数選択・20件まで）</legend>{checkboxes}<button>投稿後の追加先設定を保存</button></fieldset></form><small>保存だけでは投稿や登録は行いません。次の投稿指示へ引き継ぎます。既存の登録先を削除しません。</small>",
        esc(pid),
        esc(pid)
    ));

    let missing: Vec<String> = targets
        .iter()
        .filter(|t| {
            let tid = t.get("id").and_then(Value::as_str);
            !known_lists
                .iter()
                .any(|l| l.get("id").and_then(Value::as_str) == tid)
        })
        .map(|t| esc(t.get("title").and_then(Value::as_str).unwrap_or("")))
        .collect();
    if !missing.is_empty() {
        html.push_str(&format!(
            "<p>保存済みですが一覧未取得・対象外: {}。一覧を確認してから設定を保存してください。</p>",
            missing.join("、")
        ));
    }

    if vid.is_some() {
        let yv = y.unwrap();
        html.push_str(&make_form(
            "playlist-memberships",
            "登録先を取得・再確認",
            "",
            false,
            "",
        ));
        if let Some(m) = yv.get("memberships").filter(|v| v.is_object()) {
            let m_lists = m
                .get("playlists")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let items_li: String = m_lists
                .iter()
                .map(|l| {
                    let lid = l.get("id").and_then(Value::as_str).unwrap_or("");
                    let ltitle = l.get("title").and_then(Value::as_str).unwrap_or("");
                    let mlabel = match l.get("membership").and_then(Value::as_str) {
                        Some("member") => "登録済み",
                        Some("absent") => "未登録",
                        Some("unknown") => "取得できず・要確認",
                        _ => "未確認",
                    };
                    format!(
                        "<li><a href=\"https://www.youtube.com/playlist?list={}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a>: {}</li>",
                        esc(lid),
                        esc(ltitle),
                        esc(mlabel)
                    )
                })
                .collect();
            html.push_str(&format!(
                "<p>登録状況の取得: {}{}</p><ul>{items_li}</ul>",
                esc(&fmt_date(m.get("checkedAt").and_then(Value::as_str))),
                if m.get("partial").and_then(Value::as_bool) == Some(true) {
                    " · リストは一部のみ。未取得のリストの登録状況は未確認です。"
                } else {
                    ""
                }
            ));

            let has_known = m_lists.iter().any(|l| {
                matches!(
                    l.get("membership").and_then(Value::as_str),
                    Some("member" | "absent")
                )
            });
            let mc_busy = matches!(
                yv.get("membershipChange")
                    .and_then(|c| c.get("status"))
                    .and_then(Value::as_str),
                Some("sending" | "attention")
            );
            let m_checks: String = m_lists
                .iter()
                .map(|l| {
                    let lid = l.get("id").and_then(Value::as_str).unwrap_or("");
                    let ltitle = l.get("title").and_then(Value::as_str).unwrap_or("");
                    let mem = l.get("membership").and_then(Value::as_str).unwrap_or("");
                    let mdesc = match mem {
                        "member" => "現在所属",
                        "absent" => "現在は未所属",
                        "unknown" => "要確認",
                        _ => "未確認",
                    };
                    format!(
                        "<label class=\"youtube-check\"><input type=\"checkbox\" name=\"playlistIds\" value=\"{}\"{}{}>{}（{}）</label>",
                        esc(lid),
                        if mem == "member" { " checked" } else { "" },
                        if mem == "unknown" { " disabled" } else { "" },
                        esc(ltitle),
                        esc(mdesc)
                    )
                })
                .collect();
            html.push_str(&format!(
                "<form data-soda-action=\"playlist-memberships-save\" data-form-key=\"membership-change\">{hidden}<input type=\"hidden\" name=\"membershipHash\" value=\"{}\"><fieldset><legend>現在の所属を変更</legend><small>チェックありは所属を維持・追加、チェックなしはそのリストから外します。未確認のリストは変更しません。</small>{m_checks}<button{}>所属変更を適用（外したリストからは削除）</button></fieldset></form>",
                esc(&membership_token(Some(m))),
                if !has_known || mc_busy { " disabled" } else { "" }
            ));
            if let Some(mc) = yv.get("membershipChange").filter(|v| v.is_object()) {
                let st = mc.get("status").and_then(Value::as_str).unwrap_or("");
                html.push_str(&format!(
                    "<p role=\"status\">所属変更: {} {}</p>",
                    esc(status_label(st)),
                    esc(mc.get("error").and_then(Value::as_str).unwrap_or(""))
                ));
            }
        } else {
            html.push_str("<p>登録先は未取得です。未登録の意味ではありません。</p>");
        }

        let additions = yv.get("additions").and_then(Value::as_object);
        let add_blocked = additions.is_some_and(|m| {
            m.values().any(|r| {
                matches!(
                    r.get("status").and_then(Value::as_str),
                    Some("sending" | "attention")
                )
            })
        });
        let select_opts: String = known_lists
            .iter()
            .map(|l| {
                format!(
                    "<option value=\"{}\">{}</option>",
                    esc(l.get("id").and_then(Value::as_str).unwrap_or("")),
                    esc(l.get("title").and_then(Value::as_str).unwrap_or(""))
                )
            })
            .collect();
        html.push_str(&make_form(
            "playlist-add",
            "選択したプレイリストへ追加を指示",
            &format!(
                "<label>今すぐ追加するプレイリスト<select name=\"playlistId\" required><option value=\"\">選択してください</option>{select_opts}</select></label>"
            ),
            known_lists.is_empty() || add_blocked,
            "add",
        ));
        if let Some(adds) = additions {
            for (apid, r) in adds {
                let title = known_lists
                    .iter()
                    .find(|l| l.get("id").and_then(Value::as_str) == Some(apid.as_str()))
                    .and_then(|l| l.get("title").and_then(Value::as_str))
                    .unwrap_or(apid.as_str());
                let st = r.get("status").and_then(Value::as_str).unwrap_or("");
                let already = if r.get("alreadyPresent").and_then(Value::as_bool) == Some(true) {
                    "（登録済みのため重複追加なし）"
                } else {
                    ""
                };
                html.push_str(&format!(
                    "<p role=\"status\">{}: {} {already} {}</p>",
                    esc(title),
                    esc(status_label(st)),
                    esc(r.get("error").and_then(Value::as_str).unwrap_or(""))
                ));
            }
        }
    }

    html.push_str("</section>");
    html
}

pub fn playlists_ui(state: &Value, selected: Option<&str>) -> String {
    let lists = state.get("youtubePlaylists").filter(|v| v.is_object());
    let playlists = lists
        .and_then(|l| l.get("playlists"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let mut html = String::from(
        "<h2>プレイリスト単位の動画一覧</h2><form data-soda-action=\"playlists-refresh\"><button>自分のプレイリスト一覧を取得・更新</button></form>",
    );
    if let Some(err) = lists
        .and_then(|l| l.get("error"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        html.push_str(&format!(
            "<p role=\"alert\">{}。一覧は未確認です。</p>",
            esc(err)
        ));
    }
    if let Some(note) = lists
        .and_then(|l| l.get("verificationNote"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        html.push_str(&format!("<p role=\"status\">{}</p>", esc(note)));
    }
    html.push_str(&format!(
        "<p>取得: {}{}</p>",
        esc(&fmt_date(
            lists
                .and_then(|l| l.get("checkedAt"))
                .and_then(Value::as_str)
        )),
        if lists
            .and_then(|l| l.get("partial"))
            .and_then(Value::as_bool)
            == Some(true)
        {
            " · 一部のみ（100件まで）"
        } else {
            ""
        }
    ));

    if playlists.is_empty() {
        html.push_str(
            "<p>プレイリスト一覧は未取得、または取得した範囲にプレイリストがありません。</p>",
        );
        return html;
    }

    let active = selected
        .and_then(|sid| {
            playlists
                .iter()
                .find(|p| p.get("id").and_then(Value::as_str) == Some(sid))
        })
        .unwrap_or(&playlists[0]);
    let active_id = active.get("id").and_then(Value::as_str).unwrap_or("");
    let active_title = active.get("title").and_then(Value::as_str).unwrap_or("");

    let opts: String = playlists
        .iter()
        .map(|l| {
            let lid = l.get("id").and_then(Value::as_str).unwrap_or("");
            let ltitle = l.get("title").and_then(Value::as_str).unwrap_or("");
            format!(
                "<option value=\"{}\"{}>{}（{}件）</option>",
                esc(lid),
                if lid == active_id { " selected" } else { "" },
                esc(ltitle),
                fmt_number(l.get("itemCount"))
            )
        })
        .collect();
    html.push_str(&format!(
        "<form data-soda-action=\"playlist-items\"><label>プレイリスト<select name=\"playlistId\">{opts}</select></label><button>選択したリストの動画一覧を取得・更新</button></form><h3>{}</h3>",
        esc(active_title)
    ));

    let Some(content) = lists
        .and_then(|l| l.get("contents"))
        .and_then(|c| c.get(active_id))
        .filter(|v| v.is_object())
    else {
        html.push_str("<p>このリストの動画は未取得です。</p>");
        return html;
    };

    let items = content
        .get("items")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut video_counts: HashMap<&str, usize> = HashMap::new();
    for item in items {
        if let Some(vid) = item
            .get("videoId")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            *video_counts.entry(vid).or_insert(0) += 1;
        }
    }
    let duplicate_extras: usize = video_counts.values().map(|&v| v.saturating_sub(1)).sum();
    let next_tok = content
        .get("nextPageToken")
        .and_then(Value::as_str)
        .unwrap_or("");

    html.push_str(&format!(
        "<p>取得: {} · {}件取得{}</p><p data-playlist-duplicate-summary>取得済み範囲: {}種類の動画 · 重複登録 {duplicate_extras}件（同じ動画の2件目以降）</p><div class=\"production-table-scroll\"><table class=\"artifact-list\"><thead><tr><th>順番</th><th>動画</th><th>Studio</th></tr></thead><tbody>",
        esc(&fmt_date(content.get("checkedAt").and_then(Value::as_str))),
        items.len(),
        if !next_tok.is_empty() { " · 続きあり" } else { "" },
        video_counts.len(),
    ));

    let projects = state
        .get("projects")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    for item in items {
        let pos = item
            .get("position")
            .and_then(Value::as_u64)
            .map(|n| (n + 1).to_string())
            .unwrap_or_else(|| "未確認".to_owned());
        let vid = item.get("videoId").and_then(Value::as_str).unwrap_or("");
        let ititle = item.get("title").and_then(Value::as_str).unwrap_or("");
        let title_cell = if !vid.is_empty() {
            format!(
                "<a href=\"https://www.youtube.com/watch?v={}&amp;list={}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a>",
                esc(vid),
                esc(active_id),
                esc(ititle)
            )
        } else {
            esc(ititle)
        };
        let dup_badge = match video_counts.get(vid).copied().unwrap_or(0) {
            n if n > 1 => format!(" <span class=\"badge\">同じ動画が{n}件</span>"),
            _ => String::new(),
        };
        let expected_url = format!("https://youtu.be/{vid}");
        let matched: Vec<String> = projects
            .iter()
            .filter(|p| {
                !vid.is_empty()
                    && p.get("completion")
                        .and_then(|c| c.get("url"))
                        .and_then(Value::as_str)
                        == Some(expected_url.as_str())
            })
            .map(|p| {
                format!(
                    "<button type=\"button\" data-soda-action=\"select\" data-soda-value=\"{}\">{}</button>",
                    esc(p.get("id").and_then(Value::as_str).unwrap_or("")),
                    esc(p.get("title").and_then(Value::as_str).unwrap_or(""))
                )
            })
            .collect();
        let studio_cell = if matched.is_empty() {
            "台帳との対応なし・未確認".to_owned()
        } else {
            matched.join(" ")
        };
        html.push_str(&format!(
            "<tr><td>{pos}</td><td>{title_cell}{dup_badge}</td><td>{studio_cell}</td></tr>"
        ));
    }
    html.push_str("</tbody></table></div>");
    if !next_tok.is_empty() && items.len() < 500 {
        html.push_str(&format!(
            "<form data-soda-action=\"playlist-items\" data-form-key=\"next\"><input type=\"hidden\" name=\"playlistId\" value=\"{}\"><input type=\"hidden\" name=\"pageToken\" value=\"{}\"><button>次の50件を取得</button></form>",
            esc(active_id),
            esc(next_tok)
        ));
    }
    if !next_tok.is_empty() && items.len() >= 500 {
        html.push_str("<p>取得上限500件です。続きはYouTubeで確認してください。</p>");
    }
    html
}
