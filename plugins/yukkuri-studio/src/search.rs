use crate::model::STAGES;
use crate::parse_iso_ms;
use crate::series::series_of;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

fn normalize(value: &str) -> String {
    value.nfkc().collect::<String>().to_lowercase()
}

pub fn production_status(project: &Value) -> &'static str {
    let stages_obj = project.get("stages").and_then(Value::as_object);
    let states: Vec<&str> = STAGES
        .iter()
        .map(|s| {
            stages_obj
                .and_then(|m| m.get(*s))
                .and_then(|v| v.get("status"))
                .and_then(Value::as_str)
                .unwrap_or("pending")
        })
        .collect();
    let job_status = project
        .get("job")
        .and_then(|j| j.get("status"))
        .and_then(Value::as_str);
    if states.contains(&"failed") || job_status == Some("failed") {
        return "failed";
    }
    if states.contains(&"working") || job_status == Some("working") {
        return "working";
    }
    if states.contains(&"review") {
        return "review";
    }
    if states.iter().all(|s| *s == "done") {
        return "done";
    }
    "pending"
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SearchOptions {
    pub title: String,
    pub source: String,
    #[serde(rename = "videoType")]
    pub video_type: String,
    pub publication: String,
    pub video: String,
    pub upload: String,
    #[serde(rename = "htmlReview")]
    pub html_review: String,
    pub progress: String,
    pub stage: String,
    #[serde(rename = "stageStatus")]
    pub stage_status: String,
    pub query: String,
    pub series: String,
    pub status: String,
    pub review: String,
    pub sort: String,
    pub page: usize,
}

fn valid_choice(val: Option<&str>, choices: &[&str], fallback: &str) -> String {
    match val {
        Some(v) if choices.contains(&v) => v.to_owned(),
        _ => fallback.to_owned(),
    }
}

fn trunc_chars(val: Option<&str>, max: usize) -> String {
    val.unwrap_or("").chars().take(max).collect()
}

pub fn search_options(input: Option<&Value>) -> SearchOptions {
    let get_str = |key: &str| input.and_then(|v| v.get(key)).and_then(Value::as_str);
    let progress_raw = input.and_then(|v| v.get("progress")).map(|v| match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    });
    let page_raw = input
        .and_then(|v| v.get("page"))
        .and_then(|v| match v {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.parse::<f64>().ok(),
            _ => None,
        })
        .map(|n| n.floor() as i64)
        .unwrap_or(1);
    let page = page_raw.clamp(1, 500) as usize;

    SearchOptions {
        title: trunc_chars(get_str("title"), 120),
        source: trunc_chars(get_str("source"), 120),
        video_type: valid_choice(get_str("videoType"), &["normal", "short", "unknown"], ""),
        publication: valid_choice(
            get_str("publication"),
            &[
                "none",
                "private",
                "unlisted",
                "public",
                "scheduled",
                "unknown",
            ],
            "",
        ),
        video: valid_choice(
            get_str("video"),
            &["created", "missing", "attention", "unknown"],
            "",
        ),
        upload: valid_choice(
            get_str("upload"),
            &[
                "uploaded",
                "stale",
                "deleted",
                "missing",
                "attention",
                "unknown",
            ],
            "",
        ),
        html_review: valid_choice(
            get_str("htmlReview"),
            &["pending", "approved", "changes", "stale"],
            "",
        ),
        progress: valid_choice(
            progress_raw.as_deref(),
            &["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"],
            "",
        ),
        stage: valid_choice(get_str("stage"), STAGES, ""),
        stage_status: valid_choice(
            get_str("stageStatus"),
            &["pending", "working", "review", "done", "failed"],
            "",
        ),
        query: trunc_chars(get_str("query"), 300),
        series: trunc_chars(get_str("series"), 120),
        status: valid_choice(
            get_str("status"),
            &["pending", "working", "review", "done", "failed"],
            "",
        ),
        review: valid_choice(get_str("review"), &["pending", "changes", "approved"], ""),
        sort: valid_choice(
            get_str("sort"),
            &["updated", "title", "progress"],
            "updated",
        ),
        page,
    }
}

pub struct SearchResult<'a> {
    pub options: SearchOptions,
    pub total: usize,
    pub matched: usize,
    pub pages: usize,
    pub items: Vec<&'a Value>,
}

fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();
    loop {
        match (ai.peek(), bi.peek()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(ac), Some(bc)) if ac.is_ascii_digit() && bc.is_ascii_digit() => {
                let mut an = String::new();
                while let Some(&c) = ai.peek() {
                    if c.is_ascii_digit() {
                        an.push(c);
                        ai.next();
                    } else {
                        break;
                    }
                }
                let mut bn = String::new();
                while let Some(&c) = bi.peek() {
                    if c.is_ascii_digit() {
                        bn.push(c);
                        bi.next();
                    } else {
                        break;
                    }
                }
                let av = an.parse::<u128>().unwrap_or(0);
                let bv = bn.parse::<u128>().unwrap_or(0);
                let ord = av.cmp(&bv).then_with(|| an.len().cmp(&bn.len()));
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
            (Some(_), Some(_)) => {
                let ac = ai.next().unwrap();
                let bc = bi.next().unwrap();
                let ord = ac.cmp(&bc);
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

pub fn search_projects<'a>(projects: &'a [Value], input: Option<&Value>) -> SearchResult<'a> {
    let mut options = search_options(input);
    let terms: Vec<String> = normalize(&options.query)
        .split_whitespace()
        .map(ToOwned::to_owned)
        .collect();
    let norm_title_filter = normalize(&options.title);

    let mut found: Vec<&'a Value> = projects
        .iter()
        .filter(|p| {
            let p_title = p.get("title").and_then(Value::as_str).unwrap_or("");
            if !options.title.is_empty() && !normalize(p_title).contains(&norm_title_filter) {
                return false;
            }
            let vt = p
                .get("videoType")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let pub_mode = p
                .get("publication")
                .and_then(|v| v.get("mode"))
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let video = p
                .get("completion")
                .and_then(|c| c.get("video"))
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let upload = p
                .get("completion")
                .and_then(|c| c.get("upload"))
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let html_rev = p
                .get("completion")
                .and_then(|c| c.get("htmlReviewStatus"))
                .and_then(Value::as_str)
                .unwrap_or("pending");

            if !options.video_type.is_empty() && options.video_type != vt {
                return false;
            }
            if !options.publication.is_empty() && options.publication != pub_mode {
                return false;
            }
            if !options.video.is_empty() && options.video != video {
                return false;
            }
            if !options.upload.is_empty() && options.upload != upload {
                return false;
            }
            if !options.html_review.is_empty() && options.html_review != html_rev {
                return false;
            }

            if !options.progress.is_empty() {
                let done = STAGES
                    .iter()
                    .filter(|s| {
                        p.get("stages")
                            .and_then(|st| st.get(*s))
                            .and_then(|v| v.get("status"))
                            .and_then(Value::as_str)
                            == Some("done")
                    })
                    .count();
                if done.to_string() != options.progress {
                    return false;
                }
            }

            if !options.stage.is_empty() && !options.stage_status.is_empty() {
                let st = p
                    .get("stages")
                    .and_then(|s| s.get(&options.stage))
                    .and_then(|v| v.get("status"))
                    .and_then(Value::as_str)
                    .unwrap_or("pending");
                if st != options.stage_status {
                    return false;
                }
            }

            if !options.source.is_empty() {
                if options.source == "unknown" {
                    let sv_status = p
                        .get("sourceVideo")
                        .and_then(|s| s.get("status"))
                        .and_then(Value::as_str);
                    if p.get("videoType").and_then(Value::as_str) != Some("short")
                        || !(sv_status.is_none() || sv_status == Some("unknown"))
                    {
                        return false;
                    }
                } else {
                    let key = p
                        .get("sourceVideo")
                        .and_then(|s| s.get("projectId"))
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned)
                        .or_else(|| {
                            p.get("sourceVideo")
                                .and_then(|s| s.get("file"))
                                .and_then(Value::as_str)
                                .filter(|f| !f.is_empty())
                                .map(|f| format!("file:{f}"))
                        })
                        .unwrap_or_default();
                    if key != options.source {
                        return false;
                    }
                }
            }

            if !options.series.is_empty() && series_of(p) != options.series {
                return false;
            }
            if !options.status.is_empty() && production_status(p) != options.status {
                return false;
            }
            if !options.review.is_empty() {
                let rev = p
                    .get("review")
                    .and_then(|r| r.get("status"))
                    .and_then(Value::as_str)
                    .unwrap_or("pending");
                if rev != options.review {
                    return false;
                }
            }

            if terms.is_empty() {
                return true;
            }

            let mut parts: Vec<String> = vec![
                p_title.to_owned(),
                p.get("theme")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                p.get("workDir")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                p.get("id").and_then(Value::as_str).unwrap_or("").to_owned(),
                p.get("artifactPrefix")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                p.get("imported")
                    .and_then(|i| i.get("slug"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                series_of(p),
                p.get("review")
                    .and_then(|r| r.get("note"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                p.get("sourceVideo")
                    .and_then(|s| s.get("title"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                p.get("sourceVideo")
                    .and_then(|s| s.get("chapter"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                p.get("sourceVideo")
                    .and_then(|s| s.get("file"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                p.get("sourceVideo")
                    .and_then(|s| s.get("url"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
            ];
            for s in STAGES {
                if let Some(note) = p
                    .get("stages")
                    .and_then(|st| st.get(*s))
                    .and_then(|v| v.get("note"))
                    .and_then(Value::as_str)
                {
                    parts.push(note.to_owned());
                }
            }
            let text = normalize(&parts.join("\n"));
            terms.iter().all(|term| text.contains(term))
        })
        .collect();

    found.sort_by(|a, b| {
        let primary = match options.sort.as_str() {
            "title" => natural_cmp(
                a.get("title").and_then(Value::as_str).unwrap_or(""),
                b.get("title").and_then(Value::as_str).unwrap_or(""),
            ),
            "progress" => {
                let count = |p: &Value| {
                    STAGES
                        .iter()
                        .filter(|s| {
                            p.get("stages")
                                .and_then(|st| st.get(*s))
                                .and_then(|v| v.get("status"))
                                .and_then(Value::as_str)
                                == Some("done")
                        })
                        .count()
                };
                count(b).cmp(&count(a))
            }
            _ => {
                let ta = a
                    .get("updatedAt")
                    .and_then(Value::as_str)
                    .and_then(parse_iso_ms)
                    .unwrap_or(0);
                let tb = b
                    .get("updatedAt")
                    .and_then(Value::as_str)
                    .and_then(parse_iso_ms)
                    .unwrap_or(0);
                tb.cmp(&ta)
            }
        };
        primary
            .then_with(|| {
                natural_cmp(
                    a.get("title").and_then(Value::as_str).unwrap_or(""),
                    b.get("title").and_then(Value::as_str).unwrap_or(""),
                )
            })
            .then_with(|| {
                natural_cmp(
                    a.get("id").and_then(Value::as_str).unwrap_or(""),
                    b.get("id").and_then(Value::as_str).unwrap_or(""),
                )
            })
    });

    let matched = found.len();
    let pages = matched.div_ceil(25).max(1);
    let page = options.page.min(pages);
    options.page = page;
    let start = (page - 1) * 25;
    let end = (start + 25).min(matched);
    let items = if start < matched {
        found[start..end].to_vec()
    } else {
        Vec::new()
    };

    SearchResult {
        options,
        total: projects.len(),
        matched,
        pages,
        items,
    }
}
