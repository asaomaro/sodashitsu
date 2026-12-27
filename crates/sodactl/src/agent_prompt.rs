//! Send one protected prompt and optionally observe the same current agent.
use crate::{
    Failure, agent_keys, agent_monitor,
    agent_names::{self, AgentSelector},
    client,
    machines::Server,
    ws_client::{self, CallError, Method},
};
use reqwest::Url;
use serde_json::{Value, json};
use sodashitsu_agent_observation::{Request, State};
use sodashitsu_management_client::before_deadline;
use sodashitsu_protocol::agent_keys::{Outcome, Target};
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};
use tokio::time::Instant;

const USAGE: &str = "expected agent prompt PANE|@NAME --text TEXT --url URL [--ca-file ABS] [--wait [--until idle|working|blocked] [--timeout MS]]";
fn invalid() -> Failure {
    Failure::input(USAGE)
}
fn fail(name: &'static str, message: &'static str) -> Failure {
    Failure {
        name,
        message: message.into(),
        code: 1,
    }
}
fn timeout() -> Failure {
    fail("AgentWaitTimeout", "agent wait timed out")
}
fn not_sent() -> Failure {
    fail("InputNotSent", "the management request was not sent")
}

struct Options {
    selector: AgentSelector,
    text: String,
    expect: Option<ExpectSpec>,
    url: Url,
    ca: Option<PathBuf>,
    wait: Option<(Vec<State>, u64)>,
}

struct ExpectSpec {
    source: Value,
    tab_id: String,
    project_dir: String,
    name: String,
}
impl Options {
    fn parse(args: &[OsString]) -> Result<Self, Failure> {
        let raw_sel = args.first().and_then(|s| s.to_str()).ok_or_else(invalid)?;
        let selector = AgentSelector::parse(raw_sel)
            .or_else(|| {
                (!raw_sel.starts_with('@'))
                    .then(|| AgentSelector::parse(&format!("@{raw_sel}")))
                    .flatten()
            })
            .ok_or_else(invalid)?;
        let mut wait = false;
        let mut positional_text: Option<String> = None;
        let mut until_values: Vec<String> = Vec::new();
        let mut expect_raw: Option<String> = None;
        let mut pairs = Vec::new();
        let mut rest = args[1..].iter();
        while let Some(arg) = rest.next() {
            if arg == "--wait" {
                if wait {
                    return Err(invalid());
                }
                wait = true;
            } else if arg == "--until" {
                let v = rest.next().and_then(|s| s.to_str()).ok_or_else(invalid)?;
                until_values.push(v.to_owned());
            } else if arg == "--expect" {
                if expect_raw.is_some() {
                    return Err(invalid());
                }
                let v = rest.next().and_then(|s| s.to_str()).ok_or_else(invalid)?;
                expect_raw = Some(v.to_owned());
            } else if arg.to_str().is_some_and(|s| !s.starts_with("--"))
                && positional_text.is_none()
            {
                positional_text = arg.to_str().map(str::to_owned);
            } else {
                pairs.push(arg.clone());
                pairs.push(rest.next().ok_or_else(invalid)?.clone());
            }
        }
        let expect = match expect_raw {
            None => None,
            Some(raw) => {
                let val: Value = serde_json::from_str(&raw).map_err(|_| invalid())?;
                let obj = val.as_object().ok_or_else(invalid)?;
                let source = obj.get("source").cloned().ok_or_else(invalid)?;
                let parsed_source: sodashitsu_protocol::session_tools::ReportRef =
                    serde_json::from_value(source.clone()).map_err(|_| invalid())?;
                if !parsed_source.valid() {
                    return Err(invalid());
                }
                let tab_id_str = obj
                    .get("tab_id")
                    .and_then(Value::as_str)
                    .ok_or_else(invalid)?;
                if sodashitsu_protocol::pane_invocation::parse_id(tab_id_str).is_none() {
                    return Err(invalid());
                }
                let project_dir = obj
                    .get("project_dir")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty() && s.len() <= 4096 && !s.chars().any(char::is_control))
                    .ok_or_else(invalid)?
                    .to_owned();
                let name = obj
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| sodashitsu_protocol::agent_names::AgentName::parse(s).is_some())
                    .ok_or_else(invalid)?
                    .to_owned();
                Some(ExpectSpec {
                    source,
                    tab_id: tab_id_str.to_owned(),
                    project_dir,
                    name,
                })
            }
        };
        let mut opts = client::option_pairs(&pairs, invalid)?;
        let explicit_text = opts
            .remove("--text")
            .and_then(|v| v.to_str().map(str::to_owned));
        let used_positional = explicit_text.is_none() && positional_text.is_some();
        let text = explicit_text.or(positional_text).ok_or_else(invalid)?;
        if !sodashitsu_protocol::agent_prompt::valid_text(&text) {
            return Err(invalid());
        }
        let until_present = !until_values.is_empty();
        let mut until_states = Vec::new();
        for raw in &until_values {
            let st = match raw.as_str() {
                "idle" | "done" => State::Idle,
                "working" => State::Working,
                "blocked" => State::Blocked,
                _ => return Err(invalid()),
            };
            if !until_states.contains(&st) {
                until_states.push(st);
            }
        }
        let states = if until_states.is_empty() {
            vec![State::Idle]
        } else {
            until_states
        };
        let timeout_raw = opts.remove("--timeout");
        if !wait && (until_present || timeout_raw.is_some()) {
            if used_positional {
                wait = true;
            } else {
                return Err(invalid());
            }
        }
        let millis = match timeout_raw {
            None => 60_000,
            Some(v) => v
                .to_str()
                .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|n| (1..=600_000).contains(n))
                .ok_or_else(invalid)?,
        };
        let url = opts
            .remove("--url")
            .and_then(|v| v.to_str().map(str::to_owned))
            .unwrap_or_else(|| {
                std::env::var("SODACTL_URL")
                    .or_else(|_| std::env::var("SODA_SERVER_URL"))
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "http://127.0.0.1:7780".to_owned())
            });
        let ca = opts.remove("--ca-file").map(PathBuf::from);
        if !opts.is_empty() {
            return Err(invalid());
        }
        let (url, ca) = client::server(&url, ca.as_deref().map(Path::new))?;
        Ok(Self {
            selector,
            text,
            expect,
            url,
            ca,
            wait: wait.then_some((states, millis)),
        })
    }
}

fn output(target: Target, expected: Option<usize>, write: Outcome, wait: Value) -> Value {
    json!({"version":1,"target":target,"expected_bytes":expected,"write":write,"wait":wait})
}

async fn wait_for(
    server: &Server,
    pane: Request,
    id: uuid::Uuid,
    until: &[State],
) -> Result<Value, Failure> {
    let mut active = false;
    loop {
        let started = Instant::now();
        let reply = agent_monitor::observe(server, pane).await?;
        let agent = agent_monitor::agent(reply, Some(id))?;
        let state = agent.state();
        active |= matches!(state, State::Working | State::Blocked);
        if until.contains(&state) && (state != State::Idle || active) {
            return Ok(json!({"status":"reached","observation":reply}));
        }
        tokio::time::sleep_until(started + Duration::from_millis(500)).await;
    }
}

async fn execute(options: Options) -> Result<(Value, u8), Failure> {
    let start = Instant::now();
    let overall = options
        .wait
        .as_ref()
        .map(|(_, ms)| start + Duration::from_millis(*ms));
    let send_deadline = overall.map_or(start + Duration::from_secs(10), |d| {
        d.min(start + Duration::from_secs(10))
    });
    let preflight = async {
        let server = Server::connect(options.url, options.ca).await?;
        let request = server.request(reqwest::Method::GET, "api/v1/ws")?;
        let mut socket = ws_client::Socket::connect(request, &server.origin()).await?;
        let (pane, fixed) =
            agent_names::resolve(&mut socket, &options.selector, send_deadline).await?;
        agent_keys::reject_self(pane).await?;
        let observed = agent_monitor::observe(&server, pane).await?;
        let agent = agent_monitor::agent(observed, fixed)?;
        let target = Target::new(
            pane.workspace_id(),
            pane.pane_id(),
            pane.run_id(),
            agent.id(),
        )
        .ok_or_else(client::network)?;
        socket.check_before_send().map_err(|_| not_sent())?;
        Ok::<_, Failure>((server, socket, pane, target))
    };
    let (server, mut socket, pane, target) = before_deadline(send_deadline, preflight)
        .await
        .ok_or_else(not_sent)??;
    if Instant::now() >= send_deadline {
        return Err(not_sent());
    }
    let (method, params) = match options.expect {
        Some(expect) => (
            Method::AgentPromptChecked,
            json!({
                "workspace_id": target.workspace_id,
                "pane_id": target.pane_id,
                "run_id": target.run_id,
                "agent_id": target.agent_id,
                "text": options.text,
                "source": expect.source,
                "tab_id": expect.tab_id,
                "project_dir": expect.project_dir,
                "name": expect.name,
            }),
        ),
        None => (
            Method::AgentPrompt,
            json!({
                "workspace_id": target.workspace_id,
                "pane_id": target.pane_id,
                "run_id": target.run_id,
                "agent_id": target.agent_id,
                "text": options.text,
            }),
        ),
    };
    // Do not wrap this future in an external timeout: it distinguishes unsent
    // from transport loss after the frame may have been buffered.
    let reply = socket
        .call_with_start(method, params, send_deadline, send_deadline)
        .await;
    let parsed = match reply {
        Ok(Some(value)) => {
            sodashitsu_protocol::agent_prompt::Reply::parse(&value, target, &options.text)
                .map(|r| (r.expected_bytes, r.write))
        }
        Ok(None) | Err(CallError::Unsent) => return Err(not_sent()),
        Err(CallError::Rejected(code)) if code == "authentication_required" => {
            return Err(client::unauthorized());
        }
        Err(CallError::Rejected(code))
            if matches!(
                code.as_str(),
                "run_changed" | "not_found" | "capacity" | "invalid_request" | "unsupported"
            ) =>
        {
            return Err(fail(
                "InputRejected",
                "the server rejected the input request",
            ));
        }
        Err(_) => None,
    };
    let (expected, write) = parsed.unwrap_or((None, Outcome::Unknown));
    if !matches!(write, Outcome::Written { .. }) {
        let wait = if options.wait.is_some() {
            json!({"status":"not_started"})
        } else {
            json!({"status":"not_requested"})
        };
        return Ok((output(target, expected, write, wait), 1));
    }
    let Some((until, _)) = options.wait else {
        return Ok((
            output(target, expected, write, json!({"status":"not_requested"})),
            0,
        ));
    };
    let wait = before_deadline(
        overall.expect("wait has deadline"),
        wait_for(&server, pane, target.agent_id, &until),
    )
    .await
    .unwrap_or_else(|| Err(timeout()));
    match wait {
        Ok(value) => Ok((output(target, expected, write, value), 0)),
        Err(e) => Ok((
            output(
                target,
                expected,
                write,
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
    matches!(args, [group, op, ..] if group == "agent" && op == "prompt")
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
    fn input_is_validated_before_any_connection() {
        let base = ["2222", "--text", "hello", "--url", "http://127.0.0.1:1"];
        assert!(Options::parse(&args(&base)).is_ok());
        let mut flag_text = args(&base);
        flag_text[2] = OsString::from("--until");
        assert!(Options::parse(&flag_text).is_ok());
        for extra in [
            vec!["--until", "idle"],
            vec!["--timeout", "100"],
            vec!["--wait", "--wait"],
            vec!["--wait", "--until", "unknown"],
            vec!["--wait", "--timeout", "0"],
        ] {
            let mut input = args(&base);
            input.extend(args(&extra));
            assert!(Options::parse(&input).is_err());
        }
        for text in ["", " ", "x\u{1b}", "x\u{85}"] {
            let mut input = args(&base);
            input[2] = OsString::from(text);
            assert!(Options::parse(&input).is_err());
        }
        let mut input = args(&base);
        input[2] = OsString::from("x".repeat(8193));
        assert!(Options::parse(&input).is_err());
    }
}
