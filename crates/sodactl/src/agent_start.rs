//! Start an engine once in an existing shell, then observe its readiness.
use crate::{
    Failure, agent_keys, agent_monitor, client,
    graph_reads::{self, IdSelector},
    machines::Server,
    ws_client::{self, CallError, Method},
};
use reqwest::Url;
use serde_json::{Value, json};
use sodashitsu_agent_observation::{Request as Pane, State, Status};
use sodashitsu_management_client::before_deadline;
use sodashitsu_protocol::{
    agent_keys::Outcome,
    agent_kind::AgentKind,
    agent_names::AgentName,
    agent_start::{
        NameStatus, NameStatusReply, NameStatusRequest, Reply, Request, Stage, Target, valid_argv,
    },
};
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};
use tokio::time::Instant;

pub(crate) fn engine_names() -> String {
    AgentKind::ALL
        .iter()
        .map(|kind| kind.as_str())
        .collect::<Vec<_>>()
        .join("|")
}
fn invalid() -> Failure {
    Failure::input(format!(
        "expected agent start PANE --engine {} [--name NAME] --url URL [--ca-file ABS] [--timeout MS] [-- ARG ...]",
        engine_names()
    ))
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
    engine: AgentKind,
    name: Option<AgentName>,
    argv: Vec<String>,
    url: Url,
    ca: Option<PathBuf>,
    millis: u64,
}
impl Options {
    fn parse(args: &[OsString]) -> Result<Self, Failure> {
        let first_str = args.first().and_then(|s| s.to_str()).ok_or_else(invalid)?;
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
        let (selector, name) = if let Some(pane_opt) = opts.remove("--pane") {
            let sel = pane_opt
                .to_str()
                .and_then(IdSelector::parse)
                .ok_or_else(invalid)?;
            let parsed_name = AgentName::parse(first_str).ok_or_else(invalid)?;
            (sel, Some(parsed_name))
        } else {
            let sel = IdSelector::parse(first_str).ok_or_else(invalid)?;
            let parsed_name = opts
                .remove("--name")
                .map(|v| v.to_str().and_then(AgentName::parse).ok_or_else(invalid))
                .transpose()?;
            (sel, parsed_name)
        };
        let engine = opts
            .remove("--engine")
            .or_else(|| opts.remove("--kind"))
            .and_then(|s| s.to_str())
            .and_then(AgentKind::parse)
            .ok_or_else(invalid)?;
        let url_owned = opts
            .remove("--url")
            .and_then(|s| s.to_str().map(str::to_owned))
            .unwrap_or_else(|| {
                std::env::var("SODACTL_URL")
                    .or_else(|_| std::env::var("SODA_SERVER_URL"))
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "http://127.0.0.1:7780".to_owned())
            });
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
        let (url, ca) = client::server(&url_owned, ca)?;
        Ok(Self {
            selector,
            engine,
            name,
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
    engine: AgentKind,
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
                if found.kind() != engine {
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
async fn named_readiness(
    server: &Server,
    socket: &mut ws_client::Socket,
    pane: Pane,
    target: Target,
    engine: AgentKind,
    name: AgentName,
    operation: uuid::Uuid,
    deadline: Instant,
) -> (Value, Value, u8) {
    let mut observed_id = None;
    let mut bound = None;
    let mut wrong_engine = false;
    loop {
        let started = Instant::now();
        let status = socket
            .call(
                Method::AgentStartNameStatus,
                NameStatusRequest {
                    operation_id: operation,
                }
                .parameters(),
                deadline,
            )
            .await;
        let status = match status {
            Ok(value) => NameStatusReply::parse(&value, target, operation).map(|r| r.status),
            Err(CallError::Rejected(code)) if code == "authentication_required" => {
                return (
                    json!({"status":"failed","error":"AuthenticationError"}),
                    bound.map_or_else(
                        || json!({"status":"unknown","name":name}),
                        |id| json!({"status":"bound","name":name,"agent_id":id}),
                    ),
                    3,
                );
            }
            Err(_) => None,
        };
        match status {
            Some(NameStatus::Pending) if bound.is_none() => (),
            Some(NameStatus::Bound { agent_id }) => {
                if bound.is_some_and(|id| id != agent_id)
                    || observed_id.is_some_and(|id| id != agent_id)
                {
                    return (
                        json!({"status":"failed","error":"AgentInstanceChanged"}),
                        bound.map_or_else(
                            || json!({"status":"bound","name":name,"agent_id":agent_id}),
                            |id| json!({"status":"bound","name":name,"agent_id":id}),
                        ),
                        1,
                    );
                }
                bound = Some(agent_id);
            }
            Some(NameStatus::Failed { error }) if bound.is_none() => {
                return (
                    json!({"status":"failed","error":"AgentNameAssignmentFailed"}),
                    json!({"status":"failed","name":name,"error":error.as_str()}),
                    1,
                );
            }
            _ => {
                return (
                    json!({"status":"failed","error":"AgentNameOutcomeUnknown"}),
                    bound.map_or_else(
                        || json!({"status":"unknown","name":name}),
                        |id| json!({"status":"bound","name":name,"agent_id":id}),
                    ),
                    1,
                );
            }
        }
        if wrong_engine {
            return (
                json!({"status":"failed","error":"AgentEngineChanged"}),
                bound.map_or_else(
                    || json!({"status":"unknown","name":name}),
                    |id| json!({"status":"bound","name":name,"agent_id":id}),
                ),
                1,
            );
        }
        let observation = before_deadline(deadline, agent_monitor::observe(server, pane)).await;
        let reply = match observation {
            Some(Ok(reply)) => reply,
            Some(Err(error)) => {
                return (
                    json!({"status":"failed","error":error.name}),
                    bound.map_or_else(
                        || json!({"status":"unknown","name":name}),
                        |id| json!({"status":"bound","name":name,"agent_id":id}),
                    ),
                    if error.name == "AuthenticationError" {
                        3
                    } else {
                        1
                    },
                );
            }
            None => {
                return (
                    json!({"status":"failed","error":if bound.is_some() { "AgentReadinessTimeout" } else { "AgentNameOutcomeUnknown" }}),
                    bound.map_or_else(
                        || json!({"status":"unknown","name":name}),
                        |id| json!({"status":"bound","name":name,"agent_id":id}),
                    ),
                    1,
                );
            }
        };
        match reply.status() {
            Status::Observed => match agent_monitor::agent(reply, observed_id.or(bound)) {
                Ok(agent) if agent.kind() == engine => {
                    observed_id = Some(agent.id());
                    if agent.state() == State::Idle && bound == observed_id {
                        return (
                            json!({"status":"ready","observation":reply}),
                            json!({"status":"bound","name":name,"agent_id":agent.id()}),
                            0,
                        );
                    }
                }
                Ok(_) => {
                    wrong_engine = true;
                }
                Err(error) => {
                    return (
                        json!({"status":"failed","error":error.name}),
                        bound.map_or_else(
                            || json!({"status":"unknown","name":name}),
                            |id| json!({"status":"bound","name":name,"agent_id":id}),
                        ),
                        1,
                    );
                }
            },
            Status::Unknown | Status::Unrecognized if observed_id.is_none() && bound.is_none() => {
                ()
            }
            _ => {
                let error = agent_monitor::agent(reply, observed_id.or(bound))
                    .err()
                    .map_or("AgentObservationUnavailable", |e| e.name);
                return (
                    json!({"status":"failed","error":error}),
                    bound.map_or_else(
                        || json!({"status":"unknown","name":name}),
                        |id| json!({"status":"bound","name":name,"agent_id":id}),
                    ),
                    1,
                );
            }
        }
        if before_deadline(
            deadline,
            tokio::time::sleep_until(started + Duration::from_millis(500)),
        )
        .await
        .is_none()
        {
            return (
                json!({"status":"failed","error":if bound.is_some() { "AgentReadinessTimeout" } else { "AgentNameOutcomeUnknown" }}),
                bound.map_or_else(
                    || json!({"status":"unknown","name":name}),
                    |id| json!({"status":"bound","name":name,"agent_id":id}),
                ),
                1,
            );
        }
    }
}
fn output(
    target: Target,
    engine: AgentKind,
    interrupt: Stage,
    command: Stage,
    readiness: Value,
    initial_name: Option<Value>,
) -> Value {
    let mut value = json!({"version":1,"target":target,"engine":engine.as_str(),"interrupt":interrupt,"command":command,"readiness":readiness});
    if let Some(name) = initial_name {
        value["initial_name"] = name;
    }
    value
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
    let params = if let Some(name) = options.name {
        let remaining = deadline
            .saturating_duration_since(Instant::now())
            .as_millis()
            .min(300_000);
        if remaining == 0 {
            return Err(not_sent());
        }
        Request::parameters_named(
            target,
            options.engine,
            &options.argv,
            name,
            remaining as u32,
        )
        .ok_or_else(invalid)?
    } else {
        Request::parameters(target, options.engine, &options.argv).ok_or_else(invalid)?
    };
    let result = socket
        .call_with_start(Method::AgentStart, params, deadline, deadline)
        .await;
    let parsed = match result {
        Ok(Some(value)) => {
            if options.name.is_some() {
                Reply::parse_named(&value, target, options.engine)
            } else {
                Reply::parse(&value, target, options.engine)
            }
        }
        Ok(None) | Err(CallError::Unsent) => return Err(not_sent()),
        Err(CallError::Rejected(code)) if code == "authentication_required" => {
            return Err(client::unauthorized());
        }
        Err(CallError::Rejected(code))
            if code == "agent_name_conflict" && options.name.is_some() =>
        {
            return Err(failure(
                "AgentNameConflict",
                "the agent name is already in use",
            ));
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
                options.name.map(|name| {
                    let known_incomplete = matches!(interrupt.write, Outcome::Unwritten | Outcome::Partial { .. })
                        || matches!(command.write, Outcome::Unwritten | Outcome::Partial { .. });
                    json!({"status":if known_incomplete { "not_started" } else { "unknown" },"name":name})
                }),
            ),
            1,
        ));
    }
    if let Some(name) = options.name {
        let operation = parsed.and_then(|reply| reply.operation_id);
        let (ready, initial, code) = match operation {
            Some(operation) => {
                named_readiness(
                    &server,
                    &mut socket,
                    pane,
                    target,
                    options.engine,
                    name,
                    operation,
                    deadline,
                )
                .await
            }
            None => (
                json!({"status":"failed","error":"AgentNameOutcomeUnknown"}),
                json!({"status":"unknown","name":name}),
                1,
            ),
        };
        return Ok((
            output(
                target,
                options.engine,
                interrupt,
                command,
                ready,
                Some(initial),
            ),
            code,
        ));
    }
    match readiness(&server, pane, options.engine, deadline).await {
        Ok(value) => Ok((
            output(target, options.engine, interrupt, command, value, None),
            0,
        )),
        Err(e) => Ok((
            output(
                target,
                options.engine,
                interrupt,
                command,
                json!({"status":"failed","error":e.name}),
                None,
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
    fn every_registered_engine_is_accepted_and_listed() {
        let names = engine_names();
        for kind in AgentKind::ALL {
            let input = args(&[
                "2222",
                "--engine",
                kind.as_str(),
                "--url",
                "http://127.0.0.1:1",
            ]);
            assert!(Options::parse(&input).is_ok());
            assert!(names.split('|').any(|name| name == kind.as_str()));
        }
        assert!(
            Options::parse(&args(&[
                "2222",
                "--engine",
                "unknown",
                "--url",
                "http://127.0.0.1:1"
            ]))
            .is_err()
        );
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
