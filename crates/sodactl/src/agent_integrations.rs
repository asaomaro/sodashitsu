use crate::{
    Failure, client,
    machines::Server,
    ws_client::{CallError, Method, Socket},
};
use sodashitsu_protocol::agent_integrations::{CliStatus, HookStatus, Status};
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::Instant;

const USAGE: &str = "Usage: sodactl agent integrations --url URL [--ca-file ABS] [--json]";

struct Options {
    url: reqwest::Url,
    ca: Option<PathBuf>,
    json: bool,
}
impl Options {
    fn parse(args: &[OsString]) -> Result<Self, Failure> {
        let invalid = || Failure::input(USAGE);
        let (mut url, mut ca, mut json) = (None, None, false);
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--url") if url.is_none() => {
                    url = Some(args.next().and_then(|v| v.to_str()).ok_or_else(invalid)?)
                }
                Some("--ca-file") if ca.is_none() => {
                    ca = Some(Path::new(args.next().ok_or_else(invalid)?))
                }
                Some("--json") if !json => json = true,
                _ => return Err(invalid()),
            }
        }
        let (url, ca) = client::server(url.ok_or_else(invalid)?, ca)?;
        Ok(Self { url, ca, json })
    }
}
fn table(status: &Status) -> String {
    let mut result = String::from("kind\t実行ファイル\tフック\n");
    for (kind, agent) in [
        ("claude", &status.agents.claude),
        ("codex", &status.agents.codex),
        ("copilot", &status.agents.copilot),
        ("agy", &status.agents.agy),
        ("muse", &status.agents.muse),
        ("grok", &status.agents.grok),
        ("cursor", &status.agents.cursor),
    ] {
        let cli = match agent.cli {
            CliStatus::Detected => "あり",
            CliStatus::NotDetected => "なし",
            CliStatus::Unknown => "不明",
        };
        let hook = match agent.hook {
            HookStatus::Installed => "導入済み",
            HookStatus::NeedsUpdate => "更新が必要",
            HookStatus::NotInstalled => "未導入",
            HookStatus::Unknown => "不明",
        };
        result.push_str(&format!("{kind}\t{cli}\t{hook}\n"));
    }
    result
}
async fn fetch(options: Options) -> Result<String, Failure> {
    let server = Server::connect(options.url, options.ca).await?;
    let request = server.request(reqwest::Method::GET, "api/v1/ws")?;
    let mut socket = Socket::connect(request, &server.origin()).await?;
    let reply = socket
        .call(
            Method::AgentIntegrationsStatus,
            serde_json::json!({}),
            Instant::now() + Duration::from_secs(10),
        )
        .await
        .map_err(|error| match error {
            CallError::Rejected(code) if code == "authentication_required" => {
                client::unauthorized()
            }
            _ => client::network(),
        })?;
    let status: Status = serde_json::from_value(reply).map_err(|_| client::network())?;
    if options.json {
        Ok(format!(
            "{}\n",
            serde_json::to_string(&status).map_err(|_| client::network())?
        ))
    } else {
        Ok(table(&status))
    }
}
pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let output = if matches!(args, [arg] if arg == "--help") {
        format!("{USAGE}\n")
    } else {
        let options = Options::parse(args)?;
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(Failure::io)?
            .block_on(fetch(options))?
    };
    let mut stdout = io::stdout().lock();
    stdout.write_all(output.as_bytes()).map_err(Failure::io)?;
    stdout.flush().map_err(Failure::io)
}
