use crate::{Failure, client, machines::Server};
use reqwest::{Method, Url, header};
use serde_json::{Value, json};
use sodashitsu_protocol::json::{self as strict_json, Limits};
use std::{
    collections::HashSet,
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

const MAX: usize = 4 * 1024 * 1024;
const OUTPUT_MAX: usize = 6 * (MAX + 256);
#[derive(Clone, Copy)]
struct Error(&'static str, &'static str, u8);
const ARG: Error = Error("not_sent", "invalid_arguments", 2);
const CONNECTION: Error = Error("not_sent", "invalid_connection", 2);
const OBS: Error = Error("unobserved", "observation_failed", 1);
const UNKNOWN: Error = Error("unobserved", "outcome_unknown", 1);
const OUTPUT: Error = Error("unobserved", "output_failed", 1);

struct Args {
    action: String,
    reference: Option<String>,
    url: Url,
    ca: Option<PathBuf>,
}
fn syntax() -> Failure {
    Failure::input("invalid ext arguments")
}
fn parse(args: &[OsString]) -> Result<Args, Error> {
    let action = args.first().and_then(|x| x.to_str()).ok_or(ARG)?;
    let positional = match action {
        "list" | "reload" => 1,
        "log" | "restart" => 2,
        _ => return Err(ARG),
    };
    let reference = if positional == 2 {
        Some(
            args.get(1)
                .and_then(|x| x.to_str())
                .filter(|x| {
                    !x.is_empty()
                        && x.len() <= 640
                        && x.bytes().all(|b| b.is_ascii() && !b.is_ascii_control())
                })
                .ok_or(ARG)?
                .to_owned(),
        )
    } else {
        None
    };
    let mut options =
        client::option_pairs(args.get(positional..).ok_or(ARG)?, syntax).map_err(|_| ARG)?;
    let raw_owned = options
        .remove("--url")
        .and_then(|x| x.to_str().map(str::to_owned))
        .unwrap_or_else(client::default_url);
    let raw = raw_owned.as_str();
    let ca = options.remove("--ca-file").map(Path::new);
    if !options.is_empty() {
        return Err(ARG);
    }
    let (url, ca) = client::server(raw, ca).map_err(|_| CONNECTION)?;
    Ok(Args {
        action: action.to_owned(),
        reference,
        url,
        ca,
    })
}
fn validate_list(value: &Value) -> Result<(), Error> {
    let o = value.as_object().ok_or(OBS)?;
    if !o.get("ready").is_some_and(Value::is_boolean)
        || !o
            .get("problem")
            .is_some_and(|v| v.is_null() || v.is_string())
        || !o.get("problems").is_some_and(Value::is_array)
    {
        return Err(OBS);
    }
    let rows = o.get("extensions").and_then(Value::as_array).ok_or(OBS)?;
    let mut keys = HashSet::new();
    for row in rows {
        let key = row.get("key").and_then(Value::as_str).ok_or(OBS)?;
        let id = row.get("id").and_then(Value::as_str).ok_or(OBS)?;
        if key.is_empty()
            || key.len() > 640
            || !key.bytes().all(|b| b.is_ascii() && !b.is_ascii_control())
            || !sodashitsu_extension_host::registration::identifier(id)
            || !keys.insert(key)
        {
            return Err(OBS);
        }
    }
    Ok(())
}
fn resolve<'a>(value: &'a Value, reference: &str) -> Result<&'a str, Error> {
    let rows = value["extensions"].as_array().ok_or(OBS)?;
    if let Some(row) = rows
        .iter()
        .find(|row| row["key"].as_str() == Some(reference))
    {
        return row["key"].as_str().ok_or(OBS);
    }
    let mut matches = rows
        .iter()
        .filter(|row| row["id"].as_str() == Some(reference));
    let row = matches
        .next()
        .ok_or(Error("not_sent", "target_not_found", 2))?;
    if matches.next().is_some() {
        return Err(Error("not_sent", "target_ambiguous", 2));
    }
    row["key"].as_str().ok_or(OBS)
}
async fn request(
    server: &Server,
    route: &str,
    body: Option<Value>,
    change: bool,
) -> Result<Value, Error> {
    let failed = if change { UNKNOWN } else { OBS };
    let method = if route == "api/v1/extensions" {
        Method::GET
    } else {
        Method::POST
    };
    let mut req = server
        .request(method, route)
        .map_err(|_| failed)?
        .header(header::ORIGIN, server.origin());
    if let Some(body) = body {
        req = req.json(&body);
    }
    let response = req.send().await.map_err(|_| failed)?;
    let status = response.status().as_u16();
    if matches!(status, 400 | 401 | 403 | 404 | 409 | 413 | 429) {
        return Err(Error(
            "rejected",
            if matches!(status, 401 | 403) {
                "auth_rejected"
            } else {
                "http_rejected"
            },
            3,
        ));
    }
    if status != 200 || !client::json_response(&response) {
        return Err(failed);
    }
    let bytes = client::response_bytes(response, MAX)
        .await
        .map_err(|_| failed)?;
    strict_json::parse(
        &bytes,
        Limits {
            input_bytes: MAX,
            output_bytes: MAX,
            max_depth: 64,
            max_nodes: 65_536,
        },
    )
    .map_err(|_| failed)
}
async fn execute(args: Args) -> Result<Value, Error> {
    let server = Server::connect(args.url, args.ca)
        .await
        .map_err(|_| CONNECTION)?;
    if args.action == "reload" {
        let result = request(&server, "api/v1/extensions/reload", None, true).await?;
        if result.get("completed") != Some(&Value::Bool(true)) {
            return Err(UNKNOWN);
        }
        return Ok(result);
    }
    let list = request(&server, "api/v1/extensions", None, false).await?;
    validate_list(&list)?;
    if args.action == "list" {
        return Ok(list);
    }
    let key = resolve(&list, args.reference.as_deref().ok_or(ARG)?)?;
    let change = args.action == "restart";
    let result = request(
        &server,
        if change {
            "api/v1/extensions/restart"
        } else {
            "api/v1/extensions/log"
        },
        Some(json!({"key":key})),
        change,
    )
    .await?;
    if change {
        if result.get("completed") != Some(&Value::Bool(true)) {
            return Err(UNKNOWN);
        }
    } else if result.get("key").and_then(Value::as_str) != Some(key)
        || !result.get("dropped").is_some_and(|v| v.as_u64().is_some())
        || !result
            .get("lines")
            .and_then(Value::as_array)
            .is_some_and(|lines| {
                lines.len() <= 201
                    && lines
                        .iter()
                        .all(|v| v.as_str().is_some_and(|s| s.len() <= 4096))
            })
    {
        return Err(OBS);
    }
    Ok(result)
}
fn output(value: Value) -> Result<(), Error> {
    let raw =
        serde_json::to_string(&json!({"phase":"observed", "result":value})).map_err(|_| OUTPUT)?;
    let mut line = String::new();
    for c in raw.chars() {
        if matches!(c, '\u{007f}'..='\u{009f}' | '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        {
            use std::fmt::Write as _;
            write!(line, "\\u{:04x}", c as u32).map_err(|_| OUTPUT)?;
        } else {
            line.push(c);
        }
        if line.len() >= OUTPUT_MAX {
            return Err(OUTPUT);
        }
    }
    line.push('\n');
    let mut out = io::stdout().lock();
    out.write_all(line.as_bytes())
        .and_then(|_| out.flush())
        .map_err(|_| OUTPUT)
}
pub(super) fn run(args: &[OsString]) -> ExitCode {
    let result = (|| {
        let args = parse(args)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| CONNECTION)?;
        output(runtime.block_on(execute(args))?)
    })();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Error(phase, code, exit)) => {
            let _ = writeln!(
                io::stderr().lock(),
                "{}",
                json!({"phase":phase,"code":code})
            );
            ExitCode::from(exit)
        }
    }
}
