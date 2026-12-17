use crate::{escape_html as esc, format_jst};
use serde_json::Value;

fn fmt_date(val: Option<&str>) -> String {
    match val.and_then(format_jst) {
        Some(s) => format!("{s}（日本時間）"),
        None => "未記録".to_owned(),
    }
}

pub fn audit_ui(p: &Value) -> String {
    let head = "<section class=\"card audit\" aria-label=\"監査項目と監査結果\"><h2>監査項目と監査結果</h2>";
    let Some(a) = p
        .get("audit")
        .filter(|a| a.get("status").and_then(Value::as_str) == Some("loaded"))
    else {
        let msg = p
            .get("audit")
            .and_then(|a| a.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("監査結果は未取得・未検査です。");
        return format!("{head}<p role=\"status\">{}</p></section>", esc(msg));
    };

    let pid = p.get("id").and_then(Value::as_str).unwrap_or("");
    let files = a
        .get("files")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let render_refs = |indices: Option<&Value>| -> String {
        let mut s = String::from("<ul class=\"audit-files\">");
        if let Some(arr) = indices.and_then(Value::as_array) {
            for idx_val in arr {
                if let Some(n) = idx_val.as_u64()
                    && let Some(f) = files.get(n as usize)
                {
                    let label = f.get("label").and_then(Value::as_str).unwrap_or("");
                    let path = f.get("path").and_then(Value::as_str).unwrap_or("");
                    let sha_part = f
                        .get("sha")
                        .and_then(Value::as_str)
                        .filter(|x| !x.is_empty())
                        .map(|sha| format!("<br>根拠SHA: {}", esc(sha)))
                        .unwrap_or_default();
                    s.push_str(&format!(
                        "<li><button type=\"button\" data-soda-action=\"audit-evidence\" data-soda-value=\"{}\">{}を開く</button><small>{}{sha_part}</small></li>",
                        esc(&format!("{pid}:{n}")),
                        esc(label),
                        esc(path),
                    ));
                }
            }
        }
        s.push_str("</ul>");
        s
    };

    let field = |k: &str, v: &str| format!("<div><dt>{}</dt><dd>{}</dd></div>", esc(k), esc(v));
    let freshness = a
        .get("freshness")
        .and_then(Value::as_str)
        .unwrap_or("unknown");

    let item_html = |item: &Value| -> String {
        let name = item.get("name").and_then(Value::as_str).unwrap_or("");
        let cat = item.get("category").and_then(Value::as_str).unwrap_or("");
        let verdict = item.get("verdict").and_then(Value::as_str).unwrap_or("");
        let reference = item.get("reference").and_then(Value::as_str).unwrap_or("");
        let actual = item.get("actual").and_then(Value::as_str).unwrap_or("");
        let at_str = match item.get("at").and_then(Value::as_str) {
            Some(at) if !at.is_empty() => {
                let note = item
                    .get("timeNote")
                    .and_then(Value::as_str)
                    .unwrap_or("設定抽出時点。判定日時は未記録");
                format!("{}（{note}）", fmt_date(Some(at)))
            }
            _ => "未記録・未検査".to_owned(),
        };
        let stale_warn = if freshness != "current" {
            "<p class=\"working\">現在のHTMLへの判定は未検査です。上記は保存された調査記録です。</p>"
        } else {
            ""
        };
        format!(
            "<article class=\"card audit-item\"><h3>{}</h3><p><span class=\"badge\">{}</span></p><dl class=\"audit-fields\">{}{}{}{}</dl>{stale_warn}<details data-studio-details-key=\"{}\"><summary>この項目の根拠ファイル</summary>{}</details></article>",
            esc(name),
            esc(cat),
            field("判定", verdict),
            field("基準・適用条件", reference),
            field("実際の値・検査範囲", actual),
            field("確認日時", &at_str),
            esc(&format!("audit:{cat}:{name}")),
            render_refs(item.get("refs")),
        )
    };

    let all_items = a
        .get("items")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let stage_items: Vec<&Value> = all_items
        .iter()
        .filter(|i| i.get("category").and_then(Value::as_str) == Some("台帳の保存状態"))
        .collect();
    let mut main_items: Vec<&Value> = all_items
        .iter()
        .filter(|i| i.get("category").and_then(Value::as_str) != Some("台帳の保存状態"))
        .collect();

    let is_all_videos = a.get("sourceKind").and_then(Value::as_str) == Some("all-videos");
    if is_all_videos {
        main_items.sort_by_key(|item| {
            let cat = item.get("category").and_then(Value::as_str).unwrap_or("");
            if cat.starts_with("問題確認") {
                0
            } else if cat.contains("要確認") {
                1
            } else {
                2
            }
        });
    }

    let series_label = match a.get("series").and_then(Value::as_str) {
        Some("10sen") => "10選",
        Some("kaisetsu") => "解説",
        Some("tabi") => "旅",
        Some("top10" | "ranking") => "ランキング",
        Some("naze") => "旧なぜシリーズ",
        _ => "シリーズ未登録",
    };
    let vtype_label = match a.get("videoType").and_then(Value::as_str) {
        Some("short") => "ショート",
        Some("normal") => "通常動画",
        _ => "種別未確認",
    };

    let mut body = format!(
        "<p>{} · {} · {vtype_label}</p>",
        esc(a.get("title").and_then(Value::as_str).unwrap_or("")),
        esc(series_label)
    );
    body.push_str(&format!(
        "<p role=\"status\" class=\"{}\"><strong>{}</strong></p>",
        if freshness == "current" {
            ""
        } else {
            "working"
        },
        esc(a.get("htmlMessage").and_then(Value::as_str).unwrap_or(""))
    ));
    body.push_str(&format!(
        "<dl class=\"audit-fields\">{}{}{}{}</dl>",
        field(
            if is_all_videos {
                "調査日時"
            } else {
                "設定抽出日時"
            },
            &fmt_date(a.get("at").and_then(Value::as_str)),
        ),
        field(
            "対象HTML",
            a.get("html")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("未生成・未検査"),
        ),
        field(
            "監査対象HTML SHA-256",
            a.get("sha")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("未生成・未検査"),
        ),
        field(
            "現在のHTML SHA-256",
            a.get("currentSha")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("照合不能"),
        ),
    ));
    body.push_str("<p>判定は保存済みの調査記録です。歴史的な抽出値と現行標準・適用時点を区別しています。指摘がない項目も合格とは扱いません。</p>");
    for item in main_items {
        body.push_str(&item_html(item));
    }
    if !stage_items.is_empty() {
        body.push_str(&format!(
            "<details data-studio-details-key=\"audit-ledger-history\"><summary>台帳に保存された旧工程の状態（{}項目）</summary><p>今回の独立検査の結果とは別に、元の工程状態とメモを表示しています。</p>",
            stage_items.len()
        ));
        for item in stage_items {
            body.push_str(&item_html(item));
        }
        body.push_str("</details>");
    }

    body.push_str("<h3>静止画で確認した結果</h3><p>保存画像の所見です。画像と現在HTMLの同一SHA対応は独立に検証されていません。設定値の照合や現在の動画全体の合否とは別に読みます。</p>");
    let visuals = a
        .get("visuals")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    if visuals.is_empty() {
        body.push_str("<p>この動画の静止画レビューは未登録・未検査です。</p>");
    } else {
        for v in visuals {
            let refs_key: String = v
                .get("refs")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_u64)
                        .map(|n| n.to_string())
                        .collect::<Vec<_>>()
                        .join(":")
                })
                .unwrap_or_default();
            body.push_str(&format!(
                "<article class=\"card\"><dl class=\"audit-fields\">{}{}{}</dl><details data-studio-details-key=\"{}\"><summary>画像とレビュー記録</summary>{}</details></article>",
                field("画像での所見", v.get("summary").and_then(Value::as_str).unwrap_or("")),
                field("確認範囲", v.get("scope").and_then(Value::as_str).unwrap_or("")),
                field("画像確認日時", &fmt_date(v.get("at").and_then(Value::as_str))),
                esc(&format!("audit-visual:{refs_key}")),
                render_refs(v.get("refs")),
            ));
        }
    }

    let raw_findings = a.get("rawFindings").and_then(Value::as_u64).unwrap_or(0);
    let summary_label = if is_all_videos {
        "調査資料一式（台本・検査記録・保存字幕など）".to_owned()
    } else {
        format!("監査資料一式（参考抽出 {raw_findings}件）")
    };
    body.push_str(&format!(
        "<details data-studio-details-key=\"audit-all-files\"><summary>{summary_label}</summary>"
    ));
    if !is_all_videos {
        body.push_str("<p>inventoryの差分は歴史的基準との参考抽出です。上の判定済みデータを優先し、抽出件数を違反件数としません。</p>");
    }
    if let Some(ext) = a.get("extractedItems").and_then(Value::as_array) {
        for v in ext {
            body.push_str(&format!(
                "<article class=\"card\"><h3>{}（参考抽出・未判定）</h3><dl class=\"audit-fields\">{}{}{}{}</dl></article>",
                esc(v.get("name").and_then(Value::as_str).unwrap_or("")),
                field("基準", v.get("reference").and_then(Value::as_str).unwrap_or("")),
                field("実際の値", v.get("actual").and_then(Value::as_str).unwrap_or("")),
                field("判定", v.get("verdict").and_then(Value::as_str).unwrap_or("")),
                field("確認日時", &fmt_date(v.get("at").and_then(Value::as_str))),
            ));
        }
    }

    format!(
        "{head}{body}{}</details></section>",
        render_refs(a.get("sourceRefs"))
    )
}
