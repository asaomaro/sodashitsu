use crate::{client, machines::Server};
use reqwest::{Method, StatusCode, header};
use serde_json::{Value, json};
use sodashitsu_work_inspection::{
    self as work, FilePath, Id, InspectReply, InspectRequest, Kind, ReadReply, ReadRequest,
};
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::{SystemTime, UNIX_EPOCH},
};

struct Error {
    phase: &'static str,
    code: &'static str,
    exit: u8,
    known: Value,
}
impl Error {
    fn new(phase: &'static str, code: &'static str, exit: u8, known: &Value) -> Self {
        Self {
            phase,
            code,
            exit,
            known: known.clone(),
        }
    }
    fn output(self) -> ExitCode {
        let value = json!({"phase":self.phase,"code":self.code,"known":self.known});
        if let Ok(line) = safe_json(&value) {
            let _ = writeln!(io::stderr().lock(), "{line}");
        }
        ExitCode::from(self.exit)
    }
}
enum Action {
    List(InspectRequest),
    Read(ReadRequest),
}
struct Args {
    url: reqwest::Url,
    ca: Option<PathBuf>,
    action: Action,
    known: Value,
}
fn parse(args: &[OsString]) -> Result<Args, Error> {
    let mut known = json!({});
    let invalid = |known: &Value| Error::new("not_sent", "invalid_input", 2, known);
    let action = args
        .get(1)
        .and_then(|s| s.to_str())
        .ok_or_else(|| invalid(&known))?;
    let mut opts = client::option_pairs(args.get(2..).unwrap_or_default(), || {
        crate::Failure::input("invalid reference command")
    })
    .map_err(|_| invalid(&known))?;
    macro_rules! take {
        ($name:expr) => {
            opts.remove($name)
                .and_then(|s| s.to_str())
                .ok_or_else(|| invalid(&known))?
        };
    }
    let action = match action {
        "list" => {
            let id = Id::parse(take!("--workspace")).map_err(|_| invalid(&known))?;
            known["workspace_id"] = json!(id);
            let kind = match take!("--kind") {
                "claude" => Kind::Claude,
                "codex" => Kind::Codex,
                _ => return Err(invalid(&known)),
            };
            Action::List(InspectRequest::new(id, kind).map_err(|_| invalid(&known))?)
        }
        "read" => {
            let catalogue = Id::parse(take!("--catalogue-id")).map_err(|_| invalid(&known))?;
            known["catalogue_id"] = json!(catalogue);
            let item = Id::parse(take!("--item-id")).map_err(|_| invalid(&known))?;
            known["item_id"] = json!(item);
            let path = opts
                .remove("--path")
                .map(|s| {
                    s.to_str()
                        .ok_or_else(|| invalid(&known))
                        .and_then(|s| FilePath::parse(s).map_err(|_| invalid(&known)))
                })
                .transpose()?;
            Action::Read(ReadRequest::new(catalogue, item, path).map_err(|_| invalid(&known))?)
        }
        _ => return Err(invalid(&known)),
    };
    let url = match opts.remove("--url") {
        Some(v) => v.to_str().map(str::to_owned).ok_or_else(|| invalid(&known))?,
        None => client::default_url(),
    };
    let ca = opts.remove("--ca-file").map(Path::new);
    if !opts.is_empty() {
        return Err(invalid(&known));
    }
    let (url, ca) = client::server(&url, ca).map_err(|_| invalid(&known))?;
    Ok(Args {
        url,
        ca,
        action,
        known,
    })
}

// The DTO encoding is bounded; at most six ASCII bytes are emitted for each input byte.
fn safe_json(value: &impl serde::Serialize) -> Result<String, ()> {
    let raw = serde_json::to_string(value).map_err(|_| ())?;
    if raw.len() > work::limits::LARGE_BYTES + 128 {
        return Err(());
    }
    let mut out = String::new();
    for ch in raw.chars() {
        if matches!(ch as u32, 0x7f..=0x9f | 0x061c | 0x200e..=0x200f | 0x202a..=0x202e | 0x2066..=0x2069)
        {
            use std::fmt::Write as _;
            write!(out, "\\u{:04x}", ch as u32).map_err(|_| ())?;
        } else {
            out.push(ch);
        }
    }
    if out.len() > (work::limits::LARGE_BYTES + 128) * 6 {
        return Err(());
    }
    Ok(out)
}
fn rejection(status: StatusCode, bytes: &[u8]) -> Option<(&'static str, u8)> {
    let v = sodashitsu_protocol::json::parse(
        bytes,
        sodashitsu_protocol::json::Limits {
            input_bytes: work::limits::SMALL_BYTES,
            output_bytes: work::limits::SMALL_BYTES,
            max_depth: 4,
            max_nodes: 16,
        },
    )
    .ok()?;
    let outer = v.as_object()?;
    let error = outer.get("error")?.as_object()?;
    if outer.len() != 1 || error.len() != 1 {
        return None;
    }
    let code = error.get("code")?.as_str()?;
    let (code, exit) = match (status.as_u16(), code) {
        (400, "work_invalid") => ("work_invalid", 1),
        (401, "authentication_required") => ("authentication_required", 3),
        (403, "origin_or_host_rejected") => ("origin_or_host_rejected", 3),
        (404, "work_not_found") => ("work_not_found", 1),
        (405, "method_not_allowed") => ("method_not_allowed", 1),
        (409, "work_stale") => ("work_stale", 1),
        (409, "work_changed") => ("work_changed", 1),
        (409, "work_unsupported") => ("work_unsupported", 1),
        (413, "input_limit") => ("input_limit", 1),
        (429, "work_busy") => ("work_busy", 1),
        (503, "work_cancelled") => ("work_cancelled", 1),
        (503, "work_io") => ("work_io", 1),
        (503, "work_internal") => ("work_internal", 1),
        (503, "unavailable") => ("unavailable", 1),
        (504, "work_timeout") => ("work_timeout", 1),
        (504, "deadline") => ("deadline", 1),
        _ => return None,
    };
    Some((code, exit))
}
async fn execute(args: Args) -> Result<(String, Option<u64>, Value), Error> {
    let known = &args.known;
    let invalid_response = || Error::new("unobserved", "invalid_response", 1, known);
    let server = Server::connect(args.url, args.ca).await.map_err(|e| {
        Error::new(
            "not_sent",
            if e.code == 2 {
                "invalid_input"
            } else {
                "connection_failed"
            },
            e.code,
            known,
        )
    })?;
    let (route, body) = match &args.action {
        Action::List(v) => ("api/v1/work/inspect", v.encode()),
        Action::Read(v) => ("api/v1/work/read", v.encode()),
    };
    let body = body.map_err(|_| Error::new("not_sent", "invalid_input", 2, known))?;
    let request = server
        .request(Method::POST, route)
        .map_err(|_| Error::new("not_sent", "connection_failed", 1, known))?
        .header(header::ORIGIN, server.origin())
        .header(header::CONTENT_TYPE, "application/json")
        .body(body);
    let response = request
        .send()
        .await
        .map_err(|_| Error::new("unobserved", "response_unavailable", 1, known))?;
    let status = response.status();
    if !client::json_response(&response) {
        return Err(invalid_response());
    }
    let limit = if status == StatusCode::OK {
        work::limits::LARGE_BYTES
    } else {
        work::limits::SMALL_BYTES
    };
    let bytes = client::response_bytes(response, limit)
        .await
        .map_err(|_| invalid_response())?;
    if status != StatusCode::OK {
        return match rejection(status, &bytes) {
            Some((code, exit)) => Err(Error::new("rejected", code, exit, known)),
            None => Err(invalid_response()),
        };
    }
    let (result, expiry) = match args.action {
        Action::List(request) => {
            let reply = InspectReply::parse(&bytes).map_err(|_| invalid_response())?;
            if reply.workspace_id() != request.workspace_id() || reply.kind() != request.kind() {
                return Err(invalid_response());
            }
            (
                serde_json::to_value(&reply).map_err(|_| invalid_response())?,
                Some(reply.expires_at().milliseconds()),
            )
        }
        Action::Read(request) => {
            let reply = ReadReply::parse(&bytes).map_err(|_| invalid_response())?;
            if reply.catalogue_id() != request.catalogue_id()
                || reply.item_id() != request.item_id()
                || reply.path() != request.path()
            {
                return Err(invalid_response());
            }
            (
                serde_json::to_value(&reply).map_err(|_| invalid_response())?,
                None,
            )
        }
    };
    let line =
        safe_json(&json!({"phase":"observed","result":result})).map_err(|_| invalid_response())?;
    Ok((line, expiry, args.known))
}
pub(super) fn run(args: &[OsString]) -> ExitCode {
    let result = (|| {
        let args = parse(args)?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| Error::new("not_sent", "connection_failed", 1, &args.known))?;
        let (line, expiry, known) = rt.block_on(execute(args))?;
        if let Some(expiry) = expiry {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| Error::new("unobserved", "invalid_response", 1, &known))?
                .as_millis();
            if now >= u128::from(expiry) {
                return Err(Error::new("unobserved", "catalogue_expired", 1, &known));
            }
        }
        let mut stdout = io::stdout().lock();
        writeln!(stdout, "{line}")
            .and_then(|_| stdout.flush())
            .map_err(|_| Error::new("unobserved", "output_io", 1, &known))?;
        Ok(())
    })();
    result.map_or_else(Error::output, |()| ExitCode::SUCCESS)
}
