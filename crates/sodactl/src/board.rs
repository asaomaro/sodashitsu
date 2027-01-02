use serde_json::{Value, json};
use std::{env, ffi::OsString, process::ExitCode};

const BOARD_USAGE: &str = "Usage:
  sodactl board channels [--url URL]
  sodactl board create NAME [--description TEXT] [--url URL]
  sodactl board read CHANNEL [--limit N] [--url URL]
  sodactl board post CHANNEL MESSAGE [--author NAME] [--role agent|human|captain] [--pin] [--url URL]";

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
        println!("{BOARD_USAGE}");
        return ExitCode::SUCCESS;
    }
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("sodactl board: runtime error: {e}");
            return ExitCode::from(1);
        }
    };
    match rt.block_on(run_async(&args)) {
        Ok(val) => {
            println!("{}", serde_json::to_string_pretty(&val).unwrap_or_default());
            ExitCode::SUCCESS
        }
        Err(msg) => {
            eprintln!("sodactl board: {msg}");
            ExitCode::from(2)
        }
    }
}

async fn run_async(args: &[String]) -> Result<Value, String> {
    let sub = args[0].as_str();
    let mut url = default_url();
    let mut description = String::new();
    let mut author = env::var("SODA_AGENT_NAME").ok().filter(|s| !s.is_empty());
    let mut role = String::from("agent");
    let mut pinned = false;
    let mut limit: usize = 50;
    let mut positional: Vec<String> = Vec::new();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--url" => url = next_val(args, &mut i, "--url")?,
            "--description" => description = next_val(args, &mut i, "--description")?,
            "--author" => author = Some(next_val(args, &mut i, "--author")?),
            "--role" => role = next_val(args, &mut i, "--role")?,
            "--limit" => {
                limit = next_val(args, &mut i, "--limit")?
                    .parse()
                    .map_err(|_| "invalid --limit".to_string())?;
            }
            "--pin" => pinned = true,
            other => positional.push(other.to_owned()),
        }
        i += 1;
    }

    let _ = rustls::crypto::ring::default_provider().install_default();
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
        "channels" => {
            let resp = apply_auth(client.get(format!("{base}/api/v1/board/channels")))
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
            let name = positional
                .first()
                .ok_or_else(|| "missing channel NAME".to_string())?;
            let resp = apply_auth(client.post(format!("{base}/api/v1/board/channels")))
                .json(&json!({ "name": name, "description": description }))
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
        "read" => {
            let channel = positional
                .first()
                .ok_or_else(|| "missing CHANNEL".to_string())?;
            let resp = apply_auth(client.get(format!(
                "{base}/api/v1/board/channels/{channel}/messages"
            )))
            .send()
            .await
            .map_err(|e| format!("request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("server returned {}", resp.status()));
            }
            let mut val = resp
                .json::<Value>()
                .await
                .map_err(|e| format!("invalid json: {e}"))?;
            if let Some(arr) = val.get_mut("messages").and_then(|v| v.as_array_mut()) {
                if arr.len() > limit {
                    let drop_n = arr.len() - limit;
                    arr.drain(0..drop_n);
                }
            }
            Ok(val)
        }
        "post" => {
            let channel = positional
                .first()
                .ok_or_else(|| "missing CHANNEL".to_string())?;
            if positional.len() < 2 {
                return Err("missing MESSAGE".into());
            }
            let body = positional[1..].join(" ");
            let pane_id = env::var("SODA_PANE_ID").ok().filter(|s| !s.trim().is_empty());
            let resp = apply_auth(
                client.post(format!("{base}/api/v1/board/channels/{channel}/messages")),
            )
            .json(&json!({
                "authorType": role,
                "authorName": author,
                "paneId": pane_id,
                "body": body,
                "pinned": pinned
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
        _ => Err(format!("unknown board subcommand '{sub}'\n{BOARD_USAGE}")),
    }
}
