//! Read session tools through either the current pane or an authenticated target.
use crate::{
    Failure, client,
    graph_reads::{self, IdSelector},
    machines::Server,
    ws_client::{CallError, Method, Socket},
};
use reqwest::Url;
use serde_json::{Value, json};
use sodashitsu_protocol::{
    json as wire,
    session_tools::{NOTES_REPLY_BYTES, Notes, TODOS_REPLY_BYTES, Todos},
};
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::Instant;

const USAGE: &str = "expected sodactl agent notes|todos [PANE --url URL [--ca-file ABS]]";
const DEADLINE: Duration = Duration::from_secs(5);

#[derive(Clone, Copy)]
enum Read {
    Notes,
    Todos,
}
impl Read {
    fn maximum(self) -> usize {
        match self {
            Self::Notes => NOTES_REPLY_BYTES,
            Self::Todos => TODOS_REPLY_BYTES,
        }
    }
    fn validate(self, value: &Value) -> Result<Vec<u8>, Failure> {
        let bytes = serde_json::to_vec(value).map_err(|_| client::network())?;
        match self {
            Self::Notes => {
                Notes::parse(&bytes).map_err(|_| client::network())?;
            }
            Self::Todos => {
                Todos::parse(&bytes).map_err(|_| client::network())?;
            }
        }
        Ok(bytes)
    }
    fn method(self) -> Method {
        match self {
            Self::Notes => Method::AgentSessionNotes,
            Self::Todos => Method::AgentSessionTodos,
        }
    }
}
enum Target {
    Current,
    Explicit {
        selector: IdSelector,
        url: Url,
        ca: Option<PathBuf>,
    },
}
struct Command {
    read: Read,
    target: Target,
}
fn invalid() -> Failure {
    Failure::input(USAGE)
}
impl Command {
    fn parse(args: &[OsString]) -> Result<Self, Failure> {
        let [group, operation, rest @ ..] = args else {
            return Err(invalid());
        };
        if group != "agent" {
            return Err(invalid());
        }
        let read = match operation.to_str() {
            Some("notes") => Read::Notes,
            Some("todos") => Read::Todos,
            _ => return Err(invalid()),
        };
        if rest.is_empty() {
            return Ok(Self {
                read,
                target: Target::Current,
            });
        }
        let selector = rest[0]
            .to_str()
            .and_then(IdSelector::parse)
            .ok_or_else(invalid)?;
        let mut options = client::option_pairs(&rest[1..], invalid)?;
        let url = options
            .remove("--url")
            .and_then(|s| s.to_str())
            .ok_or_else(invalid)?;
        let ca = options.remove("--ca-file").map(Path::new);
        if !options.is_empty() {
            return Err(invalid());
        }
        let (url, ca) = client::server(url, ca)?;
        Ok(Self {
            read,
            target: Target::Explicit { selector, url, ca },
        })
    }
}

async fn explicit(
    read: Read,
    selector: IdSelector,
    url: Url,
    ca: Option<PathBuf>,
    deadline: Instant,
) -> Result<Vec<u8>, Failure> {
    let server = Server::connect(url, ca).await?;
    let request = server.request(reqwest::Method::GET, "api/v1/ws")?;
    let mut socket = Socket::connect(request, &server.origin()).await?;
    let target = graph_reads::current_terminal(&mut socket, &selector, deadline).await?;
    let params = json!({"workspace_id": target.workspace_id(), "pane_id": target.pane_id(), "run_id": target.run_id()});
    let value = socket
        .call(read.method(), params, deadline)
        .await
        .map_err(|e| match e {
            CallError::Rejected(code)
                if code == "authentication_required" || code == "unauthorized" =>
            {
                client::unauthorized()
            }
            _ => client::network(),
        })?;
    read.validate(&value)
}

#[cfg(target_os = "linux")]
async fn current(read: Read, deadline: Instant) -> Result<Vec<u8>, Failure> {
    use crate::pane_invocation::linux::{exchange_bytes, scope};
    use sodashitsu_protocol::pane_invocation::{Failure as Rejection, Operation, Reply, parse_id};
    let (address, mut request) = scope().ok_or_else(client::unauthorized)?;
    request.operation = match read {
        Read::Notes => Operation::AgentSessionNotes,
        Read::Todos => Operation::AgentSessionTodos,
    };
    let line = exchange_bytes(
        &address,
        &request,
        nix::unistd::geteuid().as_raw(),
        deadline,
        read.maximum(),
        None,
    )
    .await?;
    if let Some(Reply::Rejected(reason)) = Reply::parse(&line) {
        return Err(if reason == Rejection::Unauthorized {
            client::unauthorized()
        } else {
            client::network()
        });
    }
    let raw = line
        .strip_suffix(b"\n")
        .filter(|raw| !raw.contains(&b'\n'))
        .ok_or_else(client::network)?;
    let value = wire::parse(
        raw,
        wire::Limits {
            input_bytes: read.maximum(),
            output_bytes: read.maximum(),
            max_depth: 12,
            max_nodes: 8192,
        },
    )
    .map_err(|_| client::network())?;
    let fields = value
        .as_object()
        .filter(|o| o.len() == 2)
        .ok_or_else(client::network)?;
    if fields.get("version").and_then(Value::as_u64) != Some(1) {
        return Err(client::network());
    }
    let result = fields
        .get("result")
        .and_then(Value::as_object)
        .filter(|o| o.len() == 3)
        .ok_or_else(client::network)?;
    if result
        .get("pane_id")
        .and_then(Value::as_str)
        .and_then(parse_id)
        != Some(request.target.pane_id)
        || result
            .get("run_id")
            .and_then(Value::as_str)
            .and_then(parse_id)
            != Some(request.target.run_id)
    {
        return Err(client::network());
    }
    read.validate(result.get("data").ok_or_else(client::network)?)
}
#[cfg(not(target_os = "linux"))]
async fn current(_read: Read, _deadline: Instant) -> Result<Vec<u8>, Failure> {
    Err(client::network())
}

pub(super) fn matches(args: &[OsString]) -> bool {
    matches!(args, [group, op, ..] if group == "agent" && (op == "notes" || op == "todos"))
}
pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let command = Command::parse(args)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| client::network())?;
    let bytes = runtime.block_on(async {
        let deadline = Instant::now() + DEADLINE;
        sodashitsu_management_client::before_deadline(deadline, async {
            match command.target {
                Target::Current => current(command.read, deadline).await,
                Target::Explicit { selector, url, ca } => {
                    explicit(command.read, selector, url, ca, deadline).await
                }
            }
        })
        .await
        .ok_or_else(client::network)?
    })?;
    let mut stdout = io::stdout().lock();
    stdout.write_all(&bytes).map_err(Failure::io)?;
    writeln!(stdout).map_err(Failure::io)?;
    stdout.flush().map_err(Failure::io)
}
