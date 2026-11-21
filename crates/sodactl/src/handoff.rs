//! Transfer a current conversation through the existing sockets on A and B.
mod flow;
mod target;

use crate::{Failure, client, ws_client as socket};
use reqwest::Url;
use sodashitsu_protocol::pane_invocation::parse_id;
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};
use target::Source;
use uuid::Uuid;

const USAGE: &str = "expected sodactl work handoff --url URL [--ca-file ABS] --workspace UUID --pane UUID --run UUID --machine UUID --target-workspace UUID";

struct Args {
    url: Url,
    ca_file: Option<PathBuf>,
    source: Source,
    machine: Uuid,
    workspace: Uuid,
}

impl Args {
    fn parse(arguments: &[OsString]) -> Result<Self, Failure> {
        let usage = || Failure::input(USAGE);
        let mut options = client::option_pairs(arguments, usage)?;
        let raw_url = options
            .remove("--url")
            .and_then(|arg| arg.to_str())
            .ok_or_else(usage)?;
        let ca = options.remove("--ca-file").map(Path::new);
        let (url, ca_file) = client::server(raw_url, ca)?;
        let mut id = |name| {
            options
                .remove(name)
                .ok_or_else(usage)?
                .to_str()
                .and_then(parse_id)
                .ok_or_else(|| Failure::input("handoff requires complete canonical UUIDs"))
        };
        let source = Source {
            workspace: id("--workspace")?,
            pane: id("--pane")?,
            run: id("--run")?,
        };
        let machine = id("--machine")?;
        let workspace = id("--target-workspace")?;
        if !options.is_empty() {
            return Err(usage());
        }
        Ok(Self {
            url,
            ca_file,
            source,
            machine,
            workspace,
        })
    }
}

pub(super) fn run(args: &[OsString]) -> Result<ExitCode, Failure> {
    let args = Args::parse(args)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(Failure::io)?;
    let outcome = runtime.block_on(flow::perform(args))?;
    let mut output = io::stdout().lock();
    writeln!(output, "{}", outcome.value).map_err(Failure::io)?;
    output.flush().map_err(Failure::io)?;
    Ok(ExitCode::from(outcome.code))
}

#[cfg(test)]
pub(super) async fn fixture_http() -> &'static reqwest::Client {
    static HTTP: tokio::sync::OnceCell<reqwest::Client> = tokio::sync::OnceCell::const_new();
    HTTP.get_or_init(|| async { crate::client::http(None).await.unwrap() })
        .await
}
