//! Name the current agent and resolve explicit name references without retargeting.
use crate::{
    Failure, agent_monitor, client,
    graph_reads::{self, IdSelector},
    machines::Server,
    ws_client::{self, CallError, Method, Socket},
};
use reqwest::Url;
use sodashitsu_agent_observation::Request as ObservationRequest;
use sodashitsu_management_client::before_deadline;
use sodashitsu_protocol::{
    agent_keys::Target,
    agent_names::{AgentName, ResolveReply, ResolveRequest, SetReply, SetRequest},
};
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::Instant;
use uuid::Uuid;

const USAGE: &str =
    "expected agent rename PANE|@NAME (--name NAME|--clear) --url URL [--ca-file ABS]";
fn invalid() -> Failure {
    Failure::input(USAGE)
}
fn failure(name: &'static str, message: &'static str) -> Failure {
    Failure {
        name,
        message: message.into(),
        code: 1,
    }
}
fn timeout() -> Failure {
    failure("AgentNameTimeout", "agent name operation timed out")
}
fn unknown() -> Failure {
    failure(
        "AgentNameOutcomeUnknown",
        "the agent name result could not be confirmed",
    )
}
fn call_error(error: CallError, mutation: bool) -> Failure {
    match error {
        CallError::Rejected(code) => match code.as_str() {
            "authentication_required" => client::unauthorized(),
            "agent_name_conflict" => {
                failure("AgentNameConflict", "the agent name is already in use")
            }
            "agent_name_not_found" => failure("AgentNameNotFound", "the agent name is not current"),
            "run_changed" | "not_found" => {
                failure("AgentRunChanged", "the agent target has changed")
            }
            "capacity" | "observation_limit" | "unavailable" => failure(
                "AgentObservationUnavailable",
                "agent observation unavailable",
            ),
            _ if mutation => unknown(),
            _ => client::network(),
        },
        CallError::Unsent => failure("AgentNameNotSent", "the agent name request was not sent"),
        CallError::Transport | CallError::InvalidReply if mutation => unknown(),
        _ => client::network(),
    }
}

pub(super) enum AgentSelector {
    Pane(IdSelector),
    Name(AgentName),
}
impl AgentSelector {
    pub(super) fn parse(value: &str) -> Option<Self> {
        if let Some(name) = value.strip_prefix('@') {
            AgentName::parse(name).map(Self::Name)
        } else {
            IdSelector::parse(value).map(Self::Pane)
        }
    }
}
/// Resolve once. Callers must observe and check the optional fixed agent ID;
/// a name must never be resolved again after this point in the same operation.
pub(super) async fn resolve(
    socket: &mut Socket,
    selector: &AgentSelector,
    deadline: Instant,
) -> Result<(ObservationRequest, Option<Uuid>), Failure> {
    match selector {
        AgentSelector::Pane(pane) => Ok((
            graph_reads::current_fork_source(socket, pane, deadline).await?,
            None,
        )),
        AgentSelector::Name(name) => {
            let response = socket
                .call(
                    Method::AgentNameResolve,
                    ResolveRequest { name: *name }.parameters(),
                    deadline,
                )
                .await
                .map_err(|e| call_error(e, false))?;
            let target = ResolveReply::parse(&response, *name)
                .ok_or_else(client::network)?
                .target;
            let pane = ObservationRequest::new(target.workspace_id, target.pane_id, target.run_id)
                .map_err(|_| client::network())?;
            Ok((pane, Some(target.agent_id)))
        }
    }
}
struct Options {
    selector: AgentSelector,
    name: Option<AgentName>,
    url: Url,
    ca: Option<PathBuf>,
}
impl Options {
    fn parse(args: &[OsString]) -> Result<Self, Failure> {
        let selector = args
            .first()
            .and_then(|s| s.to_str())
            .and_then(AgentSelector::parse)
            .ok_or_else(invalid)?;
        let mut pairs = Vec::new();
        let mut clear = false;
        let mut positional_name: Option<AgentName> = None;
        let mut rest = args[1..].iter();
        while let Some(arg) = rest.next() {
            if arg == "--clear" {
                if clear {
                    return Err(invalid());
                }
                clear = true;
            } else if arg.to_str().is_some_and(|s| !s.starts_with("--"))
                && positional_name.is_none()
            {
                positional_name = arg.to_str().and_then(AgentName::parse);
                if positional_name.is_none() {
                    return Err(invalid());
                }
            } else {
                pairs.push(arg.clone());
                pairs.push(rest.next().ok_or_else(invalid)?.clone());
            }
        }
        let mut options = client::option_pairs(&pairs, invalid)?;
        let flag_name = options
            .remove("--name")
            .map(|v| v.to_str().and_then(AgentName::parse).ok_or_else(invalid))
            .transpose()?;
        if flag_name.is_some() && positional_name.is_some() {
            return Err(invalid());
        }
        let name = flag_name.or(positional_name);
        if clear == name.is_some() {
            return Err(invalid());
        }
        let url_owned = options
            .remove("--url")
            .and_then(|v| v.to_str().map(str::to_owned))
            .unwrap_or_else(|| {
                std::env::var("SODACTL_URL")
                    .or_else(|_| std::env::var("SODA_SERVER_URL"))
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "http://127.0.0.1:7780".to_owned())
            });
        let ca = options.remove("--ca-file").map(Path::new);
        if !options.is_empty() {
            return Err(invalid());
        }
        let (url, ca) = client::server(&url_owned, ca)?;
        Ok(Self {
            selector,
            name,
            url,
            ca,
        })
    }
}
async fn execute(options: Options) -> Result<SetReply, Failure> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let preflight = async {
        let server = Server::connect(options.url, options.ca).await?;
        let request = server.request(reqwest::Method::GET, "api/v1/ws")?;
        let mut socket = ws_client::Socket::connect(request, &server.origin()).await?;
        let (pane, expected) = resolve(&mut socket, &options.selector, deadline).await?;
        let observed = agent_monitor::observe(&server, pane).await?;
        let found = agent_monitor::agent(observed, expected)?;
        let target = Target::new(
            pane.workspace_id(),
            pane.pane_id(),
            pane.run_id(),
            found.id(),
        )
        .ok_or_else(client::network)?;
        socket
            .check_before_send()
            .map_err(|e| call_error(e, true))?;
        Ok::<_, Failure>((socket, target))
    };
    let (mut socket, target) = before_deadline(deadline, preflight)
        .await
        .ok_or_else(timeout)??;
    let request = SetRequest {
        target,
        name: options.name,
    };
    let value = socket
        .call_with_start(
            Method::AgentNameSet,
            request.parameters(),
            deadline,
            deadline,
        )
        .await
        .map_err(|e| call_error(e, true))?
        .ok_or_else(|| call_error(CallError::Unsent, true))?;
    let reply = SetReply::parse(&value, target)
        .filter(|r| r.name == options.name)
        .ok_or_else(unknown)?;
    Ok(reply)
}
pub(super) fn matches(args: &[OsString]) -> bool {
    matches!(args, [group, op, ..] if group == "agent" && op == "rename")
}
pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let options = Options::parse(args)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| client::network())?;
    let result = runtime.block_on(execute(options))?;
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &result).map_err(|_| client::network())?;
    writeln!(out).map_err(Failure::io)?;
    out.flush().map_err(Failure::io)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn args(parts: &[&str]) -> Vec<OsString> {
        parts.iter().map(OsString::from).collect()
    }
    #[test]
    fn agent_names_arguments_are_validated_before_connecting() {
        for valid in [
            vec!["2222", "--name", "x", "--url", "http://127.0.0.1:1"],
            vec!["@abc", "--clear", "--url", "http://127.0.0.1:1"],
        ] {
            assert!(Options::parse(&args(&valid)).is_ok());
        }
        for invalid_args in [
            vec!["@", "--clear", "--url", "http://127.0.0.1:1"],
            vec!["2222", "--name", "BAD", "--url", "http://127.0.0.1:1"],
            vec![
                "2222",
                "--name",
                "x",
                "--clear",
                "--url",
                "http://127.0.0.1:1",
            ],
            vec!["2222", "--url", "http://127.0.0.1:1"],
        ] {
            assert!(Options::parse(&args(&invalid_args)).is_err());
        }
        assert!(matches!(
            AgentSelector::parse("abcd"),
            Some(AgentSelector::Pane(_))
        ));
        assert!(matches!(
            AgentSelector::parse("@abcd"),
            Some(AgentSelector::Name(_))
        ));
    }
}
