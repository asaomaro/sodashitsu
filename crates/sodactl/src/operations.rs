//! Current network operations are independent of local package management.
mod network;
mod parse;
use super::{Failure, client};
use reqwest::Url;
use serde_json::{Value, json};
use sodashitsu_apps::{CallRequest, Id, Selector};
use std::{
    ffi::OsString,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};
enum Request {
    List { key: String, target: Selector },
    Call(CallRequest),
    Known(Id),
}
struct Parsed {
    url: Url,
    ca: Option<PathBuf>,
    request: Request,
}
impl Request {
    fn id(&self) -> Option<Id> {
        match self {
            Self::Call(r) => Some(r.call_id()),
            Self::Known(id) => Some(*id),
            Self::List { .. } => None,
        }
    }
    fn route(&self) -> &'static str {
        match self {
            Self::List { .. } => "list",
            Self::Call(_) => "call",
            Self::Known(_) => "operation",
        }
    }
    fn value(&self) -> Value {
        match self {
            Self::List { key, target } => json!({"extension_key":key,"target":target}),
            Self::Call(r) => serde_json::to_value(r).expect("current JSON request"),
            Self::Known(id) => json!({"operation_id":id}),
        }
    }
}
pub(super) fn matches(args: &[OsString]) -> bool {
    args.first().is_some_and(|v| v == "plugin")
        && args
            .get(1)
            .is_some_and(|v| v == "operations" || v == "call" || v == "operation")
}
struct Failed {
    error: Failure,
    unknown: bool,
    candidates: Option<Vec<Id>>,
}
pub(super) fn run(args: &[OsString]) -> ExitCode {
    let parsed = match parse::parse(args) {
        Ok(p) => p,
        Err(error) => return failed(error, None, false, None),
    };
    let id = parsed.request.id();
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(v) => v,
        Err(_) => {
            return failed(
                client::network(),
                id,
                matches!(parsed.request, Request::Known(_)),
                None,
            );
        }
    };
    match runtime.block_on(network::execute(&parsed)) {
        Ok(value) => {
            let mut out = io::stdout().lock();
            if writeln!(out, "{value}").and_then(|_| out.flush()).is_err() {
                return failed(
                    client::network(),
                    id,
                    matches!(parsed.request, Request::Call(_) | Request::Known(_)),
                    None,
                );
            }
            ExitCode::SUCCESS
        }
        Err(Failed {
            error,
            unknown,
            candidates,
        }) => failed(error, id, unknown, candidates),
    }
}
fn failed(error: Failure, id: Option<Id>, unknown: bool, candidates: Option<Vec<Id>>) -> ExitCode {
    let mut value = json!({"error":{"name":error.name,"message":error.message},"operation_id":id,"effect":if unknown{"unknown"}else{"none"}});
    if let Some(ids) = candidates {
        value["candidate_instance_ids"] = json!(ids);
    }
    let _ = writeln!(io::stderr().lock(), "{value}");
    ExitCode::from(error.code)
}
