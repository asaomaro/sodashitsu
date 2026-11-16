//! Current network operations are independent of local package management.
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
}
async fn execute(parsed: &Parsed) -> Result<Value, Failed> {
    let before = |error| Failed {
        error,
        unknown: false,
    };
    let http = client::http(parsed.ca.clone()).await.map_err(before)?;
    let session = client::secret("SODA_SESSION").map_err(before)?;
    let is_call = matches!(parsed.request, Request::Call(_));
    let uncertain = |error| Failed {
        error,
        unknown: is_call,
    };
    let endpoint = parsed
        .url
        .join(&format!(
            "api/v1/plugin-operations/{}",
            parsed.request.route()
        ))
        .map_err(|_| before(client::network()))?;
    let response = http
        .post(endpoint)
        .header(
            reqwest::header::COOKIE,
            format!("soda_rust_session={session}"),
        )
        .json(&parsed.request.value())
        .send()
        .await
        .map_err(|_| uncertain(client::network()))?;
    if !response.status().is_success() {
        let code = if response.status() == 401 { 3 } else { 1 };
        let rejected = matches!(
            response.status().as_u16(),
            400 | 401 | 403 | 404 | 409 | 413 | 429
        );
        return Err(Failed {
            unknown: is_call && !rejected,
            error: Failure {
                name: if code == 3 {
                    "AuthenticationError"
                } else {
                    "RequestRejected"
                },
                message: "operation request rejected".into(),
                code,
            },
        });
    }
    let bytes = client::bounded_body(response, 512 * 1024 + 4096)
        .await
        .map_err(uncertain)?;
    sodashitsu_protocol::json::parse(
        &bytes,
        sodashitsu_protocol::json::Limits {
            input_bytes: 512 * 1024 + 4096,
            output_bytes: 512 * 1024 + 4096,
            max_depth: 16,
            max_nodes: 16384,
        },
    )
    .map_err(|_| uncertain(client::network()))
}
pub(super) fn run(args: &[OsString]) -> ExitCode {
    let parsed = match parse::parse(args) {
        Ok(p) => p,
        Err(error) => return failed(error, None, false),
    };
    let id = parsed.request.id();
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(v) => v,
        Err(_) => return failed(client::network(), id, false),
    };
    match runtime.block_on(execute(&parsed)) {
        Ok(value) => {
            let mut out = io::stdout().lock();
            if writeln!(out, "{value}").and_then(|_| out.flush()).is_err() {
                return failed(
                    client::network(),
                    id,
                    matches!(parsed.request, Request::Call(_)),
                );
            }
            ExitCode::SUCCESS
        }
        Err(Failed { error, unknown }) => failed(error, id, unknown),
    }
}
fn failed(error: Failure, id: Option<Id>, unknown: bool) -> ExitCode {
    let value = json!({"error":{"name":error.name,"message":error.message},"operation_id":id,"effect":if unknown{"unknown"}else{"none"}});
    let _ = writeln!(io::stderr().lock(), "{value}");
    ExitCode::from(error.code)
}
