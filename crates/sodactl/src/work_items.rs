use serde_json::{Value, json};
use std::{env, ffi::OsString, process::ExitCode};

const WORK_ITEM_USAGE: &str = "Usage:
  sodactl work-item list [--url URL]
  sodactl work-item create TITLE [--description TEXT] [--status todo|in_progress|review|done] [--priority high|medium|low] [--assignee NAME] [--workspace LABEL] [--source manual|captain|board|agent|outlook|teams] [--url URL]
  sodactl work-item update ID [--title TEXT] [--description TEXT] [--status todo|in_progress|review|done] [--priority high|medium|low] [--assignee NAME] [--url URL]
  sodactl work-item delete ID [--url URL]";

fn default_url() -> String {
    env::var("SODA_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "http://127.0.0.1:7780".into())
}

fn next_val(args: &[String], i: &mut usize, flag: &str) -> Result<String, String> {
    *i += 1;
    args.get(*i)
        .cloned()
        .ok_or_else(|| format!("missing value for {flag}"))
}

pub(crate) fn run(raw: &[OsString]) -> ExitCode {
    let args: Vec<String> = raw
        .iter()
        .map(|s| s.to_string_lossy().into_owned())
        .collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        println!("{WORK_ITEM_USAGE}");
        return ExitCode::SUCCESS;
    }
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("sodactl work-item: runtime error: {e}");
            return ExitCode::from(1);
        }
    };
    match rt.block_on(run_async(&args)) {
        Ok(val) => {
            println!("{}", serde_json::to_string_pretty(&val).unwrap_or_default());
            ExitCode::SUCCESS
        }
        Err(msg) => {
            eprintln!("sodactl work-item: {msg}");
            ExitCode::from(2)
        }
    }
}

async fn run_async(args: &[String]) -> Result<Value, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let sub = args[0].as_str();
    let mut url = default_url();
    let mut title: Option<String> = None;
    let mut description: Option<String> = None;
    let mut status: Option<String> = None;
    let mut priority: Option<String> = None;
    let mut assignee: Option<String> = None;
    let mut workspace: Option<String> = None;
    let mut source: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--url" => url = next_val(args, &mut i, "--url")?,
            "--title" => title = Some(next_val(args, &mut i, "--title")?),
            "--description" => description = Some(next_val(args, &mut i, "--description")?),
            "--status" => status = Some(next_val(args, &mut i, "--status")?),
            "--priority" => priority = Some(next_val(args, &mut i, "--priority")?),
            "--assignee" => assignee = Some(next_val(args, &mut i, "--assignee")?),
            "--workspace" => workspace = Some(next_val(args, &mut i, "--workspace")?),
            "--source" => source = Some(next_val(args, &mut i, "--source")?),
            other => positional.push(other.to_owned()),
        }
        i += 1;
    }

    let base = url.trim_end_matches('/');
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| format!("http client error: {e}"))?;
    let session = env::var("SODA_SESSION").ok().filter(|s| !s.trim().is_empty());
    let apply_auth = |req: reqwest::RequestBuilder| -> reqwest::RequestBuilder {
        if let Some(tok) = &session {
            req.bearer_auth(tok)
        } else {
            req
        }
    };

    match sub {
        "list" => {
            let resp = apply_auth(client.get(format!("{base}/api/v1/work-items")))
                .send()
                .await
                .map_err(|e| format!("request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("server returned {}", resp.status()));
            }
            resp.json::<Value>()
                .await
                .map_err(|e| format!("invalid json: {e}"))
        }
        "create" => {
            let item_title = title
                .or_else(|| {
                    if positional.is_empty() {
                        None
                    } else {
                        Some(positional.join(" "))
                    }
                })
                .ok_or_else(|| "missing TITLE".to_string())?;
            let pane_id = env::var("SODA_PANE_ID").ok().filter(|s| !s.trim().is_empty());
            let resp = apply_auth(client.post(format!("{base}/api/v1/work-items")))
                .json(&json!({
                    "title": item_title,
                    "description": description,
                    "status": status,
                    "priority": priority,
                    "assignee": assignee,
                    "workspaceLabel": workspace,
                    "paneId": pane_id,
                    "source": source.unwrap_or_else(|| "agent".into()),
                }))
                .send()
                .await
                .map_err(|e| format!("request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("server returned {}", resp.status()));
            }
            resp.json::<Value>()
                .await
                .map_err(|e| format!("invalid json: {e}"))
        }
        "update" => {
            let id = positional
                .first()
                .ok_or_else(|| "missing ID".to_string())?;
            let resp = apply_auth(client.post(format!("{base}/api/v1/work-items/{id}")))
                .json(&json!({
                    "title": title,
                    "description": description,
                    "status": status,
                    "priority": priority,
                    "assignee": assignee,
                }))
                .send()
                .await
                .map_err(|e| format!("request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("server returned {}", resp.status()));
            }
            resp.json::<Value>()
                .await
                .map_err(|e| format!("invalid json: {e}"))
        }
        "delete" => {
            let id = positional
                .first()
                .ok_or_else(|| "missing ID".to_string())?;
            let resp = apply_auth(client.delete(format!("{base}/api/v1/work-items/{id}")))
                .send()
                .await
                .map_err(|e| format!("request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("server returned {}", resp.status()));
            }
            resp.json::<Value>()
                .await
                .map_err(|e| format!("invalid json: {e}"))
        }
        _ => Err(format!("unknown work-item subcommand '{sub}'\n{WORK_ITEM_USAGE}")),
    }
}
