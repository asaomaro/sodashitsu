//! Read-only monitoring of current local agents.
use crate::{
    Failure,
    agent_names::{self, AgentSelector},
    agent_read, client, graph_reads,
    machines::Server,
    ws_client::Socket,
};
use reqwest::{Method, StatusCode, Url};
use serde_json::{Value, json};
use sodashitsu_agent_observation::{Agent, Reply, Request, State, Status};
use sodashitsu_protocol::{json as wire, pane_invocation::parse_id};
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::time::Instant;
use uuid::Uuid;

const USAGE: &str =
    "expected agent list|read PANE|@NAME|explain PANE|@NAME|wait PANE|@NAME [--until idle,done,blocked] --url URL";
const PANE_BYTES: usize = 2 * 1024 * 1024;
const OUTPUT_BYTES: usize = 4 * 1024 * 1024;

enum Action {
    List,
    Read(AgentSelector, Option<usize>, bool),
    Explain(AgentSelector),
    Wait(AgentSelector, Vec<State>, u64),
}
struct Command {
    action: Action,
    url: Url,
    ca: Option<PathBuf>,
}
fn invalid() -> Failure {
    Failure::input(USAGE)
}
fn error(name: &'static str, message: &'static str) -> Failure {
    Failure {
        name,
        message: message.into(),
        code: 1,
    }
}
fn unavailable() -> Failure {
    error(
        "AgentObservationUnavailable",
        "agent observation unavailable",
    )
}
fn changed() -> Failure {
    error("AgentRunChanged", "the agent run has changed")
}
fn instance_changed() -> Failure {
    error("AgentInstanceChanged", "the agent instance has changed")
}
fn target_unavailable() -> Failure {
    error("AgentTargetUnavailable", "agent target unavailable")
}
fn number(value: &OsString, max: u64) -> Result<u64, Failure> {
    value
        .to_str()
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|n| (1..=max).contains(n))
        .ok_or_else(invalid)
}
impl Command {
    fn parse(args: &[OsString]) -> Result<Self, Failure> {
        let operation = args.get(1).and_then(|s| s.to_str()).ok_or_else(invalid)?;
        let offset = if operation == "list" { 2 } else { 3 };
        let selector = if offset == 3 {
            Some(
                AgentSelector::parse(args.get(2).and_then(|s| s.to_str()).ok_or_else(invalid)?)
                    .ok_or_else(invalid)?,
            )
        } else {
            None
        };
        let mut raw_until: Vec<String> = Vec::new();
        let mut raw_output = false;
        let mut pair_args: Vec<OsString> = Vec::new();
        let mut rest = args.get(offset..).ok_or_else(invalid)?.iter();
        while let Some(arg) = rest.next() {
            if arg == "--until" {
                let v = rest.next().and_then(|s| s.to_str()).ok_or_else(invalid)?;
                raw_until.push(v.to_owned());
            } else if arg == "--raw" && operation == "read" && !raw_output {
                raw_output = true;
            } else {
                pair_args.push(arg.clone());
                pair_args.push(rest.next().ok_or_else(invalid)?.clone());
            }
        }
        let mut options = client::option_pairs(&pair_args, invalid)?;
        let url_owned = options
            .remove("--url")
            .and_then(|v| v.to_str().map(str::to_owned))
            .unwrap_or_else(client::default_url);
        let url = url_owned.as_str();
        let ca = options.remove("--ca-file").map(Path::new);
        let action = match operation {
            "list" => {
                if !raw_until.is_empty() {
                    return Err(invalid());
                }
                Action::List
            }
            "read" => {
                if !raw_until.is_empty() {
                    return Err(invalid());
                }
                Action::Read(
                    selector.ok_or_else(invalid)?,
                    options
                        .remove("--lines")
                        .map(|v| number(v, 500).map(|n| n as usize))
                        .transpose()?,
                    raw_output,
                )
            }
            "explain" => {
                if !raw_until.is_empty() {
                    return Err(invalid());
                }
                Action::Explain(selector.ok_or_else(invalid)?)
            }
            "wait" => {
                let states = if !raw_until.is_empty() {
                    let mut parsed = Vec::new();
                    for raw in &raw_until {
                        for part in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                            let st = match part {
                                "idle" | "done" => State::Idle,
                                "working" => State::Working,
                                "blocked" => State::Blocked,
                                "unknown" => State::Unknown,
                                _ => return Err(invalid()),
                            };
                            if !parsed.contains(&st) {
                                parsed.push(st);
                            }
                        }
                    }
                    if parsed.is_empty() {
                        return Err(invalid());
                    }
                    parsed
                } else {
                    vec![State::Idle, State::Blocked]
                };
                let timeout = options
                    .remove("--timeout")
                    .map(|v| number(v, 600_000))
                    .transpose()?
                    .unwrap_or(60_000);
                Action::Wait(selector.ok_or_else(invalid)?, states, timeout)
            }
            _ => return Err(invalid()),
        };
        if !options.is_empty() {
            return Err(invalid());
        }
        let (url, ca) = client::server(url, ca)?;
        Ok(Self { action, url, ca })
    }
}
fn fresh(reply: Reply) -> Result<Reply, Failure> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| u64::try_from(d.as_millis()).ok())
        .ok_or_else(unavailable)?;
    if !reply.fresh_at(now) {
        return Err(unavailable());
    }
    Ok(reply)
}
pub(super) fn agent(reply: Reply, fixed: Option<Uuid>) -> Result<Agent, Failure> {
    match reply.status() {
        Status::Observed => {
            let found = reply.agent().ok_or_else(unavailable)?;
            if fixed.is_some_and(|id| id != found.id()) {
                return Err(instance_changed());
            }
            Ok(found)
        }
        Status::Unrecognized if fixed.is_some() => Err(instance_changed()),
        Status::Unrecognized => Err(target_unavailable()),
        Status::NotRunning => Err(changed()),
        _ => Err(unavailable()),
    }
}
pub(super) async fn observe(server: &Server, target: Request) -> Result<Reply, Failure> {
    let started = Instant::now();
    let reply = agent_read::observe(server, target)
        .await
        .map_err(|e| match e.name {
            "AgentTargetUnavailable" | "AgentRunChanged" => changed(),
            "InputBusy" => unavailable(),
            _ => e,
        })?;
    if started.elapsed() >= Duration::from_secs(5) {
        return Err(unavailable());
    }
    fresh(reply)
}
fn screen(bytes: &[u8], target: Request, lines: Option<usize>) -> Result<Vec<String>, Failure> {
    let value = wire::parse(
        bytes,
        wire::Limits {
            input_bytes: PANE_BYTES,
            output_bytes: PANE_BYTES,
            max_depth: 8,
            max_nodes: 4200,
        },
    )
    .map_err(|_| client::network())?;
    let obj = value.as_object().ok_or_else(client::network)?;
    let nullable = |key: &str, valid: fn(&Value) -> bool| {
        obj.get(key).is_some_and(|v| v.is_null() || valid(v))
    };
    if obj.len() != 7
        || value["pane_id"].as_str().and_then(parse_id) != Some(target.pane_id())
        || !matches!(
            value["status"].as_str(),
            Some("running" | "failed" | "exited" | "not_running")
        )
        || !nullable("run_id", |v| v.as_str().and_then(parse_id).is_some())
        || !nullable("pid", |v| {
            v.as_u64().is_some_and(|n| u32::try_from(n).is_ok())
        })
        || !nullable("exit", Value::is_object)
        || !nullable("error", Value::is_string)
        || !nullable("terminal", Value::is_object)
    {
        return Err(client::network());
    }
    if value["status"] != "running"
        || value["run_id"].as_str().and_then(parse_id) != Some(target.run_id())
    {
        return Err(changed());
    }
    let terminal = value["terminal"].as_object().ok_or_else(client::network)?;
    let rows = terminal
        .get("rows")
        .and_then(Value::as_u64)
        .filter(|n| (1..=4096).contains(n))
        .ok_or_else(client::network)? as usize;
    let screen = terminal
        .get("screen")
        .and_then(Value::as_array)
        .filter(|s| s.len() == rows)
        .ok_or_else(client::network)?;
    let mut result = Vec::with_capacity(rows);
    let mut size = 0usize;
    for row in screen {
        let row = row.as_str().ok_or_else(client::network)?;
        size = size.checked_add(row.len()).ok_or_else(client::network)?;
        if size > 512 * 1024 {
            return Err(client::network());
        }
        result.push(row.to_owned());
    }
    if let Some(lines) = lines {
        result.drain(..rows.saturating_sub(lines));
    }
    Ok(result)
}
async fn get_screen(
    server: &Server,
    target: Request,
    lines: Option<usize>,
) -> Result<Vec<String>, Failure> {
    let response = server
        .request(Method::GET, &format!("api/v1/panes/{}", target.pane_id()))?
        .send()
        .await
        .map_err(|_| client::network())?;
    match response.status() {
        StatusCode::UNAUTHORIZED => return Err(client::unauthorized()),
        StatusCode::NOT_FOUND | StatusCode::CONFLICT => return Err(changed()),
        StatusCode::OK if client::json_response(&response) => (),
        _ => return Err(client::network()),
    }
    screen(
        &client::bounded_body(response, PANE_BYTES).await?,
        target,
        lines,
    )
}
fn encode(value: &Value) -> Result<Vec<u8>, Failure> {
    let raw = serde_json::to_string(value).map_err(|_| client::network())?;
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        if matches!(c, '\u{007f}'..='\u{009f}' | '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}')
        {
            use std::fmt::Write as _;
            write!(out, "\\u{:04x}", c as u32).map_err(|_| client::network())?;
        } else {
            out.push(c);
        }
        if out.len() > OUTPUT_BYTES {
            return Err(client::network());
        }
    }
    Ok(out.into_bytes())
}
async fn execute(command: Command, deadline: Instant) -> Result<Vec<u8>, Failure> {
    let server = Server::connect(command.url, command.ca).await?;
    let request = server.request(Method::GET, "api/v1/ws")?;
    let mut socket = Socket::connect(request, &server.origin()).await?;
    let value = match command.action {
        Action::List => {
            let candidates = graph_reads::current_candidates(&mut socket, deadline).await?;
            let mut agents = Vec::new();
            let mut previous = None;
            for (tab, target) in candidates {
                if let Some(at) = previous {
                    tokio::time::sleep_until(at + Duration::from_millis(250)).await;
                }
                previous = Some(Instant::now());
                let reply = observe(&server, target).await?;
                match reply.status() {
                    Status::Unrecognized => (),
                    Status::Observed => {
                        let found = agent(reply, None)?;
                        agents.push(json!({"workspace_id":target.workspace_id(),"tab_id":tab,"pane_id":target.pane_id(),"run_id":target.run_id(),"observed_at":reply.observed_at(),"expires_at":reply.expires_at(),"agent":found}));
                    }
                    _ => {
                        agent(reply, None)?;
                    }
                }
            }
            json!({"version":1,"agents":agents})
        }
        Action::Read(selector, lines, raw) => {
            let (target, fixed) = agent_names::resolve(&mut socket, &selector, deadline).await?;
            let started = Instant::now();
            let first = agent(observe(&server, target).await?, fixed)?;
            let screen = get_screen(&server, target, lines).await?;
            tokio::time::sleep_until(started + Duration::from_millis(250)).await;
            agent(observe(&server, target).await?, Some(first.id()))?;
            if raw {
                return Ok(screen.join("\n").into_bytes());
            }
            let cleaned: Vec<String> = screen
                .into_iter()
                .map(|line| crate::shortcuts::strip_ansi(&line))
                .collect();
            json!({"version":1,"workspace_id":target.workspace_id(),"pane_id":target.pane_id(),"run_id":target.run_id(),"agent_id":first.id(),"screen":cleaned})
        }
        Action::Explain(selector) => {
            let (target, fixed) = agent_names::resolve(&mut socket, &selector, deadline).await?;
            let reply = observe(&server, target).await?;
            let found = agent(reply, fixed)?;
            let screen = get_screen(&server, target, Some(60)).await.ok();
            json!({
                "version": 1,
                "workspace_id": target.workspace_id(),
                "pane_id": target.pane_id(),
                "run_id": target.run_id(),
                "agent_id": found.id(),
                "kind": found.kind(),
                "state": found.state(),
                "evidence": found.evidence(),
                "screen": screen,
            })
        }
        Action::Wait(selector, until, _) => {
            let (target, mut fixed) =
                agent_names::resolve(&mut socket, &selector, deadline).await?;
            loop {
                let started = Instant::now();
                let reply = observe(&server, target).await?;
                let found = agent(reply, fixed)?;
                fixed = Some(found.id());
                if until.contains(&found.state()) {
                    break serde_json::to_value(reply).map_err(|_| client::network())?;
                }
                tokio::time::sleep_until(started + Duration::from_millis(500)).await;
            }
        }
    };
    encode(&value)
}
pub(super) fn matches(args: &[OsString]) -> bool {
    matches!(args, [group, op, ..] if group == "agent" && (op == "list" || op == "read" || op == "explain" || op == "wait"))
}
pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let command = Command::parse(args)?;
    let (duration, timeout_error) = match command.action {
        Action::Wait(_, _, ms) => (
            Duration::from_millis(ms),
            error("AgentWaitTimeout", "agent wait timed out"),
        ),
        Action::List => (Duration::from_secs(30), unavailable()),
        Action::Read(_, _, _) | Action::Explain(_) => (Duration::from_secs(10), unavailable()),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| client::network())?;
    let bytes = runtime.block_on(async {
        let deadline = Instant::now() + duration;
        sodashitsu_management_client::before_deadline(deadline, execute(command, deadline))
            .await
            .ok_or(timeout_error)?
    })?;
    let mut stdout = io::stdout().lock();
    stdout.write_all(&bytes).map_err(Failure::io)?;
    writeln!(stdout).map_err(Failure::io)?;
    stdout.flush().map_err(Failure::io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_agent_observation::{Evidence, Kind};

    fn target() -> Request {
        Request::new(Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3)).unwrap()
    }
    fn arguments(parts: &[&str]) -> Vec<OsString> {
        parts.iter().map(OsString::from).collect()
    }
    #[test]
    fn arguments_are_bounded_before_connecting() {
        for raw in ["0", "501", "-1", "1x"] {
            assert!(
                Command::parse(&arguments(&[
                    "agent",
                    "read",
                    "0000",
                    "--url",
                    "http://localhost:1234",
                    "--lines",
                    raw
                ]))
                .is_err()
            );
        }
        for raw in ["0", "600001", "+1"] {
            assert!(
                Command::parse(&arguments(&[
                    "agent",
                    "wait",
                    "0000",
                    "--url",
                    "http://localhost:1234",
                    "--until",
                    "idle",
                    "--timeout",
                    raw
                ]))
                .is_err()
            );
        }
        assert!(
            Command::parse(&arguments(&[
                "agent",
                "wait",
                "0000",
                "--url",
                "http://localhost:1234",
                "--until",
                "unknown"
            ]))
            .is_err()
        );
        assert!(
            Command::parse(&arguments(&[
                "agent",
                "read",
                "abc",
                "--url",
                "http://localhost:1234"
            ]))
            .is_err()
        );
    }
    #[test]
    fn observations_enforce_freshness_and_identity() {
        let now = u64::try_from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_millis(),
        )
        .unwrap();
        let found = Agent::new(Uuid::from_u128(4), Kind::Codex, Evidence::None).unwrap();
        let observed = Reply::new(target(), now, Status::Observed, Some(found)).unwrap();
        assert_eq!(
            agent(fresh(observed).unwrap(), None).unwrap().state(),
            State::Unknown
        );
        assert_eq!(
            agent(observed, Some(Uuid::from_u128(5))).unwrap_err().name,
            "AgentInstanceChanged"
        );
        let unrecognized = Reply::new(target(), now, Status::Unrecognized, None).unwrap();
        assert_eq!(
            agent(unrecognized, None).unwrap_err().name,
            "AgentTargetUnavailable"
        );
        assert_eq!(
            agent(unrecognized, Some(found.id())).unwrap_err().name,
            "AgentInstanceChanged"
        );
        assert_eq!(
            fresh(Reply::new(target(), now - 6000, Status::Unknown, None).unwrap())
                .unwrap_err()
                .name,
            "AgentObservationUnavailable"
        );
        assert_eq!(
            agent(
                Reply::new(target(), now, Status::NotRunning, None).unwrap(),
                None
            )
            .unwrap_err()
            .name,
            "AgentRunChanged"
        );
    }
    fn pane(rows: usize) -> Value {
        json!({"pane_id":target().pane_id(),"run_id":target().run_id(),"status":"running","pid":123,"exit":null,"error":null,"terminal":{"rows":rows,"screen":vec!["";rows]}})
    }
    #[test]
    fn screen_accepts_maximum_rows_and_rejects_changed_or_invalid_data() {
        let mut value = pane(4096);
        value["terminal"]["screen"][4095] = json!("last");
        assert_eq!(
            screen(value.to_string().as_bytes(), target(), Some(1)).unwrap(),
            vec!["last"]
        );
        value["run_id"] = json!(Uuid::from_u128(9));
        assert_eq!(
            screen(value.to_string().as_bytes(), target(), None)
                .unwrap_err()
                .name,
            "AgentRunChanged"
        );
        value["run_id"] = json!(target().run_id());
        value["terminal"]["rows"] = json!(4097);
        assert!(screen(value.to_string().as_bytes(), target(), None).is_err());
        assert!(screen(br#"{"pane_id":1,"pane_id":2}"#, target(), None).is_err());
    }
    #[test]
    fn encoded_json_is_one_safe_line_and_round_trips() {
        let value = json!({"screen":["\u{1b}[31m\u{7f}\u{85}\u{202e}\u{2028}\n"]});
        let bytes = encode(&value).unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(
            !text.contains('\u{1b}')
                && !text.contains('\u{85}')
                && !text.contains('\u{202e}')
                && !text.contains('\n')
        );
        assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), value);
        assert_eq!(
            serde_json::from_slice::<Value>(&encode(&json!({"version":1,"agents":[]})).unwrap())
                .unwrap()["agents"],
            json!([])
        );
    }
}
