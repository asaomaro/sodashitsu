//! Send one validated sequence over the same socket that resolved the local target.
use crate::{
    Failure, agent_monitor,
    agent_names::{self, AgentSelector},
    agent_read, client, graph_reads,
    machines::Server,
    ws_client::{self, CallError, Method},
};
use reqwest::Url;
use serde_json::{Value, json};
use sodashitsu_agent_observation::{Request as AgentRequest, Status};
use sodashitsu_protocol::agent_keys::{Invalid, KeySequence, Outcome, Reply, Target};
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::Instant;

const USAGE: &str = "Usage: sodactl agent send-keys TARGET|@NAME KEY... --url URL [--ca-file ABS]";
const READ_TIME: Duration = Duration::from_secs(10);
const SEND_TIME: Duration = Duration::from_secs(2);
const REPLY_TIME: Duration = Duration::from_secs(8);

struct Options {
    selector: AgentSelector,
    keys: Vec<String>,
    bytes: usize,
    url: Url,
    ca_file: Option<PathBuf>,
}

impl Options {
    fn parse(args: &[OsString]) -> Result<Self, Failure> {
        let usage = || Failure::input(USAGE);
        let (selector, keys_and_flags) = args.split_first().ok_or_else(usage)?;
        let selector = selector
            .to_str()
            .and_then(AgentSelector::parse)
            .ok_or_else(|| {
                Failure::input(
                    "TARGET must be a canonical UUID, a prefix of at least four characters, or @NAME",
                )
            })?;
        let mut args = keys_and_flags.iter();
        let mut url = None;
        let mut ca = None;
        let mut keys = Vec::new();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--url") if url.is_none() => {
                    url = Some(
                        args.next()
                            .and_then(|value| value.to_str())
                            .ok_or_else(usage)?,
                    );
                }
                Some("--ca-file") if ca.is_none() => {
                    ca = Some(Path::new(args.next().ok_or_else(usage)?));
                }
                Some(key) if !key.starts_with("--") => keys.push(key.to_owned()),
                _ => return Err(usage()),
            }
        }
        let sequence = KeySequence::parse(&keys).map_err(|error| match error {
            Invalid::Count => Failure::input("provide between 1 and 256 keys"),
            Invalid::Key(index) => Failure::input(format!("invalid key at position {}", index + 1)),
            Invalid::Shape => usage(),
        })?;
        let default_url = client::default_url();
        let (url, ca_file) = client::server(url.unwrap_or(&default_url), ca)?;
        Ok(Self {
            selector,
            keys,
            bytes: sequence.bytes(false).len(),
            url,
            ca_file,
        })
    }

    async fn execute(self) -> Result<Value, Failure> {
        let server = Server::connect(self.url, self.ca_file).await?;
        let request = server.request(reqwest::Method::GET, "api/v1/ws")?;
        let mut socket = ws_client::Socket::connect(request, &server.origin()).await?;
        let deadline = Instant::now() + READ_TIME;
        let (pane, fixed) = match &self.selector {
            AgentSelector::Pane(selector) => (
                graph_reads::current_terminal(&mut socket, selector, deadline).await?,
                None,
            ),
            AgentSelector::Name(_) => {
                agent_names::resolve(&mut socket, &self.selector, deadline).await?
            }
        };
        reject_self(pane).await?;
        let observed = if fixed.is_some() {
            agent_monitor::observe(&server, pane).await?
        } else {
            agent_read::observe(&server, pane).await?
        };
        if matches!(observed.status(), Status::Stale | Status::NotRunning) {
            return Err(failure(
                "AgentRunChanged",
                "the selected agent or run changed",
            ));
        }
        let agent = if fixed.is_some() {
            agent_monitor::agent(observed, fixed)?
        } else {
            observed.agent().ok_or_else(|| {
                failure(
                    "AgentTargetUnavailable",
                    "the selected terminal has no current agent",
                )
            })?
        };
        let target = Target::new(
            pane.workspace_id(),
            pane.pane_id(),
            pane.run_id(),
            agent.id(),
        )
        .ok_or_else(client::network)?;

        socket.check_before_send().map_err(call_error)?;
        let now = Instant::now();
        let response = socket
            .call_with_start(
                Method::AgentSendKeys,
                target.parameters(&self.keys),
                now + SEND_TIME,
                now + REPLY_TIME,
            )
            .await
            .map_err(call_error)?
            .ok_or_else(not_sent)?;
        interpret(&response, target, self.bytes)
    }
}

pub(super) async fn reject_self(target: AgentRequest) -> Result<(), Failure> {
    #[cfg(target_os = "linux")]
    if crate::pane_invocation::linux::proves_running_target(
        sodashitsu_protocol::pane_invocation::Target {
            pane_id: target.pane_id(),
            run_id: target.run_id(),
        },
    )
    .await
    {
        return Err(failure(
            "AgentSelfTarget",
            "cannot send keys to the calling pane",
        ));
    }
    #[cfg(not(target_os = "linux"))]
    let _ = target;
    Ok(())
}

fn failure(name: &'static str, message: &str) -> Failure {
    Failure {
        name,
        message: message.into(),
        code: 1,
    }
}

fn not_sent() -> Failure {
    failure("InputNotSent", "the management request was not sent")
}

fn outcome_unknown() -> Failure {
    failure(
        "OutcomeUnknown",
        "the result of the input could not be confirmed",
    )
}

fn call_error(error: CallError) -> Failure {
    match error {
        CallError::Unsent => not_sent(),
        CallError::Transport | CallError::InvalidReply => outcome_unknown(),
        CallError::Rejected(code) => match code.as_str() {
            "authentication_required" => client::unauthorized(),
            "run_changed" | "not_found" => {
                failure("AgentRunChanged", "the selected agent or run changed")
            }
            "capacity" => failure("InputBusy", "the terminal input or observation is busy"),
            "outcome_unknown" => outcome_unknown(),
            "invalid_request" | "unsupported" => {
                failure("InputRejected", "the server rejected the input request")
            }
            _ => outcome_unknown(),
        },
    }
}

fn interpret(response: &Value, target: Target, bytes: usize) -> Result<Value, Failure> {
    match Reply::outcome(response, target, bytes) {
        Some(Outcome::Written { .. }) => Ok(json!({"ok":true,"pane_id":target.pane_id})),
        Some(Outcome::Partial { bytes }) => Err(failure(
            "PartialInput",
            &format!("the terminal accepted only {bytes} bytes of the key sequence"),
        )),
        Some(Outcome::Unwritten) => Err(failure("InputUnwritten", "no key bytes were written")),
        Some(Outcome::Unknown) | None => Err(outcome_unknown()),
    }
}

pub(super) fn matches(args: &[OsString]) -> bool {
    matches!(args, [group, command, ..] if group == "agent" && command == "send-keys")
}

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let mut stdout = io::stdout().lock();
    if matches!(args, [option] if option == "--help") {
        return writeln!(stdout, "{USAGE}").map_err(Failure::io);
    }
    let options = Options::parse(args)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| client::network())?;
    let result = runtime.block_on(options.execute())?;
    writeln!(stdout, "{result}").map_err(Failure::io)?;
    stdout.flush().map_err(Failure::io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn agent_keys_all_arguments_are_validated_before_connecting() {
        let parse =
            |args: &[&str]| Options::parse(&args.iter().map(OsString::from).collect::<Vec<_>>());
        let url = ["--url", "http://127.0.0.1:1"];
        let options = parse(&["aabb", "up", "-", "界", url[0], url[1]]).unwrap();
        assert_eq!(options.bytes, 7);
        for args in [
            vec!["abb", "enter", url[0], url[1]],
            vec!["AABB", "enter", url[0], url[1]],
            vec!["aabb", url[0], url[1]],
            vec!["aabb", "enter", "hyper+up", url[0], url[1]],
            vec!["aabb", "enter", url[0], url[1], url[0], url[1]],
            vec!["aabb", "enter", url[0], url[1], "--ca-file", "relative.pem"],
        ] {
            assert!(matches!(parse(&args), Err(Failure { code: 2, .. })));
        }
    }

    #[test]
    fn agent_keys_only_confirms_exact_full_receipts() {
        let target = Target::new(
            Uuid::from_u128(1),
            Uuid::from_u128(2),
            Uuid::from_u128(3),
            Uuid::from_u128(4),
        )
        .unwrap();
        let receipt = |write| serde_json::to_value(Reply { target, write }).unwrap();
        assert_eq!(
            interpret(&receipt(Outcome::Written { bytes: 4 }), target, 4).unwrap(),
            json!({"ok":true,"pane_id":target.pane_id})
        );
        let mut foreign = receipt(Outcome::Written { bytes: 4 });
        foreign["target"]["agent_id"] = json!(Uuid::from_u128(5));
        assert_eq!(
            interpret(&foreign, target, 4).unwrap_err().name,
            "OutcomeUnknown"
        );
        for (write, expected) in [
            (Outcome::Written { bytes: 3 }, "OutcomeUnknown"),
            (Outcome::Partial { bytes: 3 }, "PartialInput"),
            (Outcome::Unwritten, "InputUnwritten"),
            (Outcome::Unknown, "OutcomeUnknown"),
        ] {
            assert_eq!(
                interpret(&receipt(write), target, 4).unwrap_err().name,
                expected
            );
        }
        for (error, name, code) in [
            (CallError::Unsent, "InputNotSent", 1),
            (CallError::Transport, "OutcomeUnknown", 1),
            (CallError::InvalidReply, "OutcomeUnknown", 1),
            (
                CallError::Rejected("authentication_required".into()),
                "AuthenticationError",
                3,
            ),
        ] {
            let error = call_error(error);
            assert_eq!((error.name, error.code), (name, code));
        }
    }
}
