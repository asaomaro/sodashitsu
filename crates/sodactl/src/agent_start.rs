//! Start an engine once in an existing shell, then observe its readiness.
use crate::{
    Failure, agent_keys, agent_monitor, client,
    graph_reads::{self, IdSelector},
    machines::Server,
    ws_client::{self, CallError, Method},
};
use reqwest::Url;
use serde_json::{Value, json};
use sodashitsu_agent_observation::{Kind, Request as Pane, State, Status};
use sodashitsu_management_client::before_deadline;
use sodashitsu_protocol::{
    agent_keys::Outcome,
    agent_report::Engine,
    agent_start::{Reply, Request, Stage, Target, valid_argv},
};
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};
use tokio::time::Instant;

const USAGE: &str = "expected agent start PANE --engine claude|codex --url URL [--ca-file ABS] [--timeout MS] [-- ARG ...]";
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
fn not_sent() -> Failure {
    failure("InputNotSent", "the management request was not sent")
}

struct Options {
    selector: IdSelector,
    engine: Engine,
    argv: Vec<String>,
    url: Url,
    ca: Option<PathBuf>,
    millis: u64,
}
impl Options {
    fn parse(args: &[OsString]) -> Result<Self, Failure> {
        let selector = args
            .first()
            .and_then(|s| s.to_str())
            .and_then(IdSelector::parse)
            .ok_or_else(invalid)?;
        let split = args.iter().position(|s| s == "--").unwrap_or(args.len());
        let argv: Vec<String> = args
            .get(split.saturating_add(1)..)
            .unwrap_or(&[])
            .iter()
            .map(|s| s.to_str().map(str::to_owned).ok_or_else(invalid))
            .collect::<Result<_, _>>()?;
        if !valid_argv(&argv) {
            return Err(invalid());
        }
        let mut opts = client::option_pairs(&args[1..split], invalid)?;
        let engine = opts
            .remove("--engine")
            .and_then(|s| s.to_str())
            .and_then(Engine::parse)
            .ok_or_else(invalid)?;
        let url = opts
            .remove("--url")
            .and_then(|s| s.to_str())
            .ok_or_else(invalid)?;
        let ca = opts.remove("--ca-file").map(Path::new);
        let millis = match opts.remove("--timeout") {
            None => 30_000,
            Some(v) => v
                .to_str()
                .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|n| (1..=300_000).contains(n))
                .ok_or_else(invalid)?,
        };
        if !opts.is_empty() {
            return Err(invalid());
        }
        let (url, ca) = client::server(url, ca)?;
        Ok(Self {
            selector,
            engine,
            argv,
            url,
            ca,
            millis,
        })
    }
}

async fn readiness(
    server: &Server,
    pane: Pane,
    engine: Engine,
    deadline: Instant,
) -> Result<Value, Failure> {
    let mut fixed = None;
    loop {
        let started = Instant::now();
        let timed_out = || {
            if fixed.is_some() {
                failure("AgentReadinessTimeout", "agent readiness was not confirmed")
            } else {
                failure("AgentNotDetected", "agent was not detected")
            }
        };
        let reply = before_deadline(deadline, agent_monitor::observe(server, pane))
            .await
            .ok_or_else(timed_out)??;
        match reply.status() {
            Status::Observed => {
                let found = agent_monitor::agent(reply, fixed)?;
                if found.kind() != Kind::from(engine) {
                    return Err(failure(
                        "AgentEngineChanged",
                        "a different agent engine was observed",
                    ));
                }
                fixed = Some(found.id());
                if found.state() == State::Idle {
                    return Ok(json!({"status":"ready","observation":reply}));
                }
            }
            Status::Unknown | Status::Unrecognized if fixed.is_none() => (),
            Status::Unrecognized if fixed.is_some() => {
                return Err(failure(
                    "AgentInstanceChanged",
                    "the agent instance has changed",
                ));
            }
            _ => {
                agent_monitor::agent(reply, fixed)?;
            }
        }
        before_deadline(
            deadline,
            tokio::time::sleep_until(started + Duration::from_millis(500)),
        )
        .await
        .ok_or_else(|| {
            if fixed.is_some() {
                failure("AgentReadinessTimeout", "agent readiness was not confirmed")
            } else {
                failure("AgentNotDetected", "agent was not detected")
            }
        })?;
    }
}
fn output(
    target: Target,
    engine: Engine,
    interrupt: Stage,
    command: Stage,
    readiness: Value,
) -> Value {
    json!({"version":1,"target":target,"engine":engine.as_str(),"interrupt":interrupt,"command":command,"readiness":readiness})
}
async fn execute(options: Options) -> Result<(Value, u8), Failure> {
    let deadline = Instant::now() + Duration::from_millis(options.millis);
    let preflight = async {
        let server = Server::connect(options.url, options.ca).await?;
        let request = server.request(reqwest::Method::GET, "api/v1/ws")?;
        let mut socket = ws_client::Socket::connect(request, &server.origin()).await?;
        let pane =
            graph_reads::current_fork_source(&mut socket, &options.selector, deadline).await?;
        agent_keys::reject_self(pane).await?;
        let target = Target::new(pane.workspace_id(), pane.pane_id(), pane.run_id())
            .ok_or_else(client::network)?;
        socket.check_before_send().map_err(|_| not_sent())?;
        Ok::<_, Failure>((server, socket, pane, target))
    };
    let (server, mut socket, pane, target) = before_deadline(deadline, preflight)
        .await
        .ok_or_else(not_sent)??;
    if Instant::now() >= deadline {
        return Err(not_sent());
    }
    let params = Request::parameters(target, options.engine, &options.argv).ok_or_else(invalid)?;
    let result = socket
        .call_with_start(Method::AgentStart, params, deadline, deadline)
        .await;
    let parsed = match result {
        Ok(Some(value)) => Reply::parse(&value, target, options.engine),
        Ok(None) | Err(CallError::Unsent) => return Err(not_sent()),
        Err(CallError::Rejected(code)) if code == "authentication_required" => {
            return Err(client::unauthorized());
        }
        Err(_) => None,
    };
    let unknown = Stage {
        expected_bytes: None,
        write: Outcome::Unknown,
    };
    let (interrupt, command) = parsed.map_or((unknown, unknown), |r| (r.interrupt, r.command));
    if !matches!(interrupt.write, Outcome::Written { .. })
        || !matches!(command.write, Outcome::Written { .. })
    {
        return Ok((
            output(
                target,
                options.engine,
                interrupt,
                command,
                json!({"status":"not_started"}),
            ),
            1,
        ));
    }
    match readiness(&server, pane, options.engine, deadline).await {
        Ok(value) => Ok((output(target, options.engine, interrupt, command, value), 0)),
        Err(e) => Ok((
            output(
                target,
                options.engine,
                interrupt,
                command,
                json!({"status":"failed","error":e.name}),
            ),
            if e.name == "AuthenticationError" {
                3
            } else {
                1
            },
        )),
    }
}
pub(super) fn matches(args: &[OsString]) -> bool {
    matches!(args, [group, op, ..] if group == "agent" && op == "start")
}
pub(super) fn run(args: &[OsString]) -> Result<ExitCode, Failure> {
    let options = Options::parse(args)?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| client::network())?;
    let (value, code) = rt.block_on(execute(options))?;
    let mut out = io::stdout().lock();
    writeln!(out, "{value}").map_err(Failure::io)?;
    out.flush().map_err(Failure::io)?;
    Ok(ExitCode::from(code))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args(parts: &[&str]) -> Vec<OsString> {
        parts.iter().map(OsString::from).collect()
    }
    #[test]
    fn agent_start_arguments_are_bounded_before_connecting() {
        let base = ["2222", "--engine", "codex", "--url", "http://127.0.0.1:1"];
        assert!(Options::parse(&args(&base)).is_ok());
        for extra in [
            vec!["--timeout", "0"],
            vec!["--timeout", "300001"],
            vec!["--engine", "claude"],
            vec!["--", "x\n"],
        ] {
            let mut input = args(&base);
            input.extend(args(&extra));
            assert!(Options::parse(&input).is_err());
        }
        let mut input = args(&base);
        input.push("--".into());
        input.extend((0..65).map(|_| OsString::from("")));
        assert!(Options::parse(&input).is_err());
        let mut input = args(&base);
        input.push("--".into());
        input.push("x".repeat(4001).into());
        assert!(Options::parse(&input).is_err());
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            let mut input = args(&base);
            input.push("--".into());
            input.push(OsString::from_vec(vec![0xff]));
            assert!(Options::parse(&input).is_err());
        }
    }
}
