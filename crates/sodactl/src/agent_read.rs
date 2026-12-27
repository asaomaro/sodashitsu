//! Read one exact current agent run through the ordinary authenticated API.
use super::{Failure, client, machines::Server};
use reqwest::{Method, RequestBuilder, Response, StatusCode, Url, header};
use serde_json::Value;
use sodashitsu_agent_observation::{Reply, Request, limits};
use sodashitsu_protocol::{agent_usage, json as wire, pane_invocation::parse_id};
use std::{
    ffi::{OsStr, OsString},
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};

const USAGE: &str = "expected sodactl agent get|usage|subagents --workspace UUID --pane UUID --run UUID --url URL [--ca-file ABS]";

#[derive(Clone, Copy)]
enum Read {
    Observation,
    Usage,
    Subagents,
}

impl Read {
    fn parse(command: &OsStr) -> Option<Self> {
        match command.to_str()? {
            "get" => Some(Self::Observation),
            "usage" => Some(Self::Usage),
            "subagents" => Some(Self::Subagents),
            _ => None,
        }
    }

    fn route(self) -> &'static str {
        match self {
            Self::Observation => "api/v1/agents/observe",
            Self::Usage => "api/v1/agents/usage",
            Self::Subagents => "api/v1/agents/subagents",
        }
    }

    fn maximum(self) -> usize {
        match self {
            Self::Observation => limits::REPLY_BYTES,
            Self::Usage => agent_usage::REPLY_BYTES,
            Self::Subagents => 24 * 1024,
        }
    }

    fn response(self, reply: &[u8], target: Request) -> Result<Vec<u8>, Failure> {
        if matches!(self, Self::Observation) {
            let observed = parse_observation(reply, target)?;
            return observed.encode().map_err(|_| client::network());
        }
        let maximum = self.maximum();
        let limits = wire::Limits {
            input_bytes: maximum,
            output_bytes: maximum,
            max_depth: 9,
            max_nodes: maximum,
        };
        let value = wire::parse(reply, limits).map_err(|_| client::network())?;
        for (key, expected) in [
            ("workspace_id", target.workspace_id()),
            ("pane_id", target.pane_id()),
            ("run_id", target.run_id()),
        ] {
            if value.get(key).and_then(Value::as_str).and_then(parse_id) != Some(expected) {
                return Err(client::network());
            }
        }
        if value["version"] != 1 || !self.valid_result(&value) {
            return Err(client::network());
        }
        wire::encode(&value, limits)
            .map(String::into_bytes)
            .map_err(|_| client::network())
    }

    fn valid_result(self, value: &Value) -> bool {
        let Some(fields) = value.as_object() else {
            return false;
        };
        let status = value["status"].as_str();
        match self {
            Self::Usage => {
                let flags = ["scanning", "updates_stopped"];
                let progress = flags
                    .iter()
                    .filter(|flag| fields.contains_key(**flag))
                    .count();
                (progress == 0 || flags.iter().all(|flag| value[*flag].is_boolean()))
                    && fields.len() == 7 + progress
                    && value["partial"].is_boolean()
                    && match status {
                        Some("recorded") => value["usage"].is_object(),
                        Some("unreported" | "unavailable" | "not_recorded") => {
                            value.get("usage").is_some_and(Value::is_null)
                        }
                        _ => false,
                    }
            }
            Self::Subagents => {
                fields.len() == 10
                    && value.get("report_revision").is_some_and(|revision| {
                        revision.is_null() || revision.as_str().and_then(parse_id).is_some()
                    })
                    && value["list_truncated"].is_boolean()
                    && value["count_incomplete"].is_boolean()
                    && value["agents"].is_array()
                    && match status {
                        Some("reported") => value["count"].is_u64(),
                        Some("unreported") => value.get("count").is_some_and(Value::is_null),
                        _ => false,
                    }
            }
            Self::Observation => false,
        }
    }
}

struct Command {
    read: Read,
    target: Request,
    url: Url,
    ca: Option<PathBuf>,
}

fn invalid() -> Failure {
    Failure::input(USAGE)
}

impl Command {
    fn parse(args: &[OsString]) -> Result<Self, Failure> {
        let [group, operation, options @ ..] = args else {
            return Err(invalid());
        };
        if group != "agent" {
            return Err(invalid());
        }
        let read = Read::parse(operation).ok_or_else(invalid)?;
        let values = client::option_pairs(options, invalid)?;
        let ca = values.get("--ca-file").map(|value| Path::new(*value));
        let has_url = values.contains_key("--url");
        if values.len() != 3 + usize::from(has_url) + usize::from(ca.is_some()) {
            return Err(invalid());
        }
        let get = |flag| values.get(flag).and_then(|value| value.to_str());
        let id = |flag| get(flag).and_then(parse_id).ok_or_else(invalid);
        let target =
            Request::new(id("--workspace")?, id("--pane")?, id("--run")?).map_err(|_| invalid())?;
        let default_url = client::default_url();
        let (url, ca) = client::server(get("--url").unwrap_or(&default_url), ca)?;
        Ok(Self {
            read,
            target,
            url,
            ca,
        })
    }

    async fn execute(self) -> Result<Vec<u8>, Failure> {
        let session = client::secret("SODA_SESSION")?;
        let address = self
            .url
            .join(self.read.route())
            .map_err(|_| client::network())?;
        let request = client::http(self.ca)
            .await?
            .post(address)
            .header(header::COOKIE, format!("soda_rust_session={session}"));
        let bytes = fetch(send(request, self.target).await?, self.read).await?;
        self.read.response(&bytes, self.target)
    }
}

fn parse_observation(reply: &[u8], target: Request) -> Result<Reply, Failure> {
    let observed = Reply::parse(reply).map_err(|_| client::network())?;
    if observed.request() != target {
        return Err(client::network());
    }
    Ok(observed)
}

pub(super) async fn observe(server: &Server, target: Request) -> Result<Reply, Failure> {
    let read = Read::Observation;
    let mut retries = 3;
    let response = loop {
        let response = send(server.request(Method::POST, read.route())?, target).await?;
        if response.status() != StatusCode::TOO_MANY_REQUESTS {
            break response;
        }
        if retries == 0 {
            return Err(unavailable(
                "InputBusy",
                "the current agent observation is busy",
            ));
        }
        retries -= 1;
        drop(response);
        tokio::time::sleep(Duration::from_millis(250)).await;
    };
    let bytes = fetch(response, read).await?;
    parse_observation(&bytes, target)
}

async fn send(request: RequestBuilder, target: Request) -> Result<Response, Failure> {
    request
        .header(header::CONTENT_TYPE, "application/json")
        .body(target.encode().map_err(|_| invalid())?)
        .send()
        .await
        .map_err(|_| client::network())
}

async fn fetch(response: Response, read: Read) -> Result<Vec<u8>, Failure> {
    match response.status() {
        StatusCode::UNAUTHORIZED => return Err(client::unauthorized()),
        StatusCode::NOT_FOUND => {
            return Err(unavailable(
                "AgentTargetUnavailable",
                "the agent target is unavailable",
            ));
        }
        StatusCode::CONFLICT => {
            return Err(unavailable("AgentRunChanged", "the agent run has changed"));
        }
        StatusCode::OK if client::json_response(&response) => (),
        _ => return Err(client::network()),
    }
    client::bounded_body(response, read.maximum()).await
}

fn unavailable(name: &'static str, message: &'static str) -> Failure {
    Failure {
        name,
        message: message.to_owned(),
        code: 1,
    }
}

pub(super) fn matches(args: &[OsString]) -> bool {
    matches!(args, [group, operation, ..] if group == "agent" && Read::parse(operation).is_some())
}

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    if let [group, operation, rest @ ..] = args
        && group == "agent"
        && operation == "usage"
        && !rest.iter().any(|a| a == "--workspace" || a == "--pane" || a == "--run")
    {
        return run_all_usage(rest);
    }
    if let [group, operation, selector, rest @ ..] = args
        && group == "agent"
        && operation == "get"
        && selector
            .to_str()
            .is_some_and(|s| !s.is_empty() && !s.starts_with("--"))
    {
        return run_positional_get(selector.to_str().unwrap_or(""), rest);
    }
    let command = Command::parse(args)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| client::network())?;
    let bytes = runtime.block_on(command.execute())?;
    let mut stdout = io::stdout().lock();
    stdout.write_all(&bytes).map_err(Failure::io)?;
    writeln!(stdout).map_err(Failure::io)?;
    stdout.flush().map_err(Failure::io)
}

fn run_all_usage(rest: &[OsString]) -> Result<(), Failure> {
    let mut url = client::default_url();
    let mut ca: Option<PathBuf> = None;
    let mut i = 0usize;
    while i < rest.len() {
        match rest[i].to_str() {
            Some("--url") => {
                url = rest
                    .get(i + 1)
                    .and_then(|s| s.to_str())
                    .ok_or_else(invalid)?
                    .to_owned();
                i += 2;
            }
            Some("--ca-file") => {
                ca = Some(PathBuf::from(rest.get(i + 1).ok_or_else(invalid)?));
                i += 2;
            }
            Some("--json") => {
                i += 1;
            }
            _ => return Err(invalid()),
        }
    }
    let (base, ca) = client::server(&url, ca.as_deref())?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| client::network())?;
    let bytes = runtime.block_on(async {
        let session = match client::secret_for_url("SODA_SESSION", Some(base.as_str())) {
            Ok(s) => s,
            Err(_) => {
                if let Ok(token) = client::secret("SODA_TOKEN") {
                    client::login_and_cache(&base, ca.clone(), &token).await?
                } else {
                    return Err(Failure::input("SODA_SESSION is required"));
                }
            }
        };
        let http = client::http(ca.clone()).await?;
        let target = base.join("api/v1/usage").map_err(|_| client::network())?;
        let resp = http
            .get(target.clone())
            .header(header::COOKIE, format!("soda_rust_session={session}"))
            .send()
            .await
            .map_err(|_| client::network())?;
        let resp = if resp.status() == StatusCode::UNAUTHORIZED {
            if let Some(store) = client::SessionStore::default_store() {
                store.clear(base.as_str());
            }
            if let Ok(token) = client::secret("SODA_TOKEN") {
                let fresh = client::login_and_cache(&base, ca, &token).await?;
                http.get(target)
                    .header(header::COOKIE, format!("soda_rust_session={fresh}"))
                    .send()
                    .await
                    .map_err(|_| client::network())?
            } else {
                resp
            }
        } else {
            resp
        };
        client::bounded_body(resp, 4 * 1024 * 1024).await
    })?;
    let mut stdout = io::stdout().lock();
    stdout.write_all(&bytes).map_err(Failure::io)?;
    writeln!(stdout).map_err(Failure::io)?;
    stdout.flush().map_err(Failure::io)
}

fn run_positional_get(selector: &str, rest: &[OsString]) -> Result<(), Failure> {
    let opts = client::option_pairs(rest, invalid)?;
    for key in opts.keys() {
        if !matches!(*key, "--url" | "--ca-file") {
            return Err(invalid());
        }
    }
    let url_raw = opts
        .get("--url")
        .and_then(|v| v.to_str())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            std::env::var("SODACTL_URL")
                .or_else(|_| std::env::var("SODA_SERVER_URL"))
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "http://127.0.0.1:7780".to_owned())
        });
    let ca = opts.get("--ca-file").map(|v| Path::new(*v));
    let (url, ca) = client::server(&url_raw, ca)?;
    let session = client::secret("SODA_SESSION")?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| client::network())?;
    let key = selector.strip_prefix('@').unwrap_or(selector);
    let out_val = runtime.block_on(async {
        let http = client::http(ca).await?;
        let state_url = url.join("api/v1/state").map_err(|_| client::network())?;
        let resp = http
            .get(state_url)
            .header(header::COOKIE, format!("soda_rust_session={session}"))
            .send()
            .await
            .map_err(|_| client::network())?;
        if resp.status() == StatusCode::UNAUTHORIZED {
            return Err(client::unauthorized());
        }
        let body = client::bounded_body(resp, 4 * 1024 * 1024).await?;
        let state: Value = serde_json::from_slice(&body).map_err(|_| client::network())?;
        let workspaces = state
            .get("snapshot")
            .and_then(|s| s.get("workspaces"))
            .or_else(|| state.get("workspaces"))
            .and_then(Value::as_array);
        let sess_url = url
            .join("api/v1/agents/sessions")
            .map_err(|_| client::network())?;
        let sess_map: Value = match http
            .get(sess_url)
            .header(header::COOKIE, format!("soda_rust_session={session}"))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => client::bounded_body(r, 1024 * 1024)
                .await
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or(Value::Null),
            _ => Value::Null,
        };
        let sessions_arr = sess_map.get("sessions").and_then(Value::as_array);
        if let Some(ws_list) = workspaces {
            for ws in ws_list {
                let ws_id = ws
                    .get("id")
                    .or_else(|| ws.get("workspace_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if let Some(tabs) = ws.get("tabs").and_then(Value::as_array) {
                    for tab in tabs {
                        let tab_id = tab
                            .get("id")
                            .or_else(|| tab.get("tab_id"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        if let Some(panes) = tab.get("panes").and_then(Value::as_array) {
                            for pane in panes {
                                let pane_id = pane
                                    .get("id")
                                    .or_else(|| pane.get("pane_id"))
                                    .and_then(Value::as_str)
                                    .unwrap_or("");
                                let label = pane
                                    .get("label")
                                    .and_then(Value::as_str)
                                    .unwrap_or("");
                                let sess = sessions_arr.and_then(|arr| {
                                    arr.iter().find(|s| {
                                        s.get("paneId")
                                            .or_else(|| s.get("pane_id"))
                                            .and_then(Value::as_str)
                                            == Some(pane_id)
                                    })
                                });
                                let sess_name = sess
                                    .and_then(|s| s.get("name").and_then(Value::as_str))
                                    .unwrap_or("");
                                let sess_kind = sess
                                    .and_then(|s| s.get("kind").and_then(Value::as_str))
                                    .unwrap_or("");
                                let sess_instance = sess
                                    .and_then(|s| {
                                        s.get("instanceId")
                                            .or_else(|| s.get("sessionId"))
                                            .and_then(Value::as_str)
                                    })
                                    .unwrap_or("");
                                if pane_id == key
                                    || (!sess_name.is_empty() && sess_name == key)
                                    || (!label.is_empty() && label == key)
                                {
                                    return Ok(serde_json::json!({
                                        "agent": {
                                            "workspaceId": ws_id,
                                            "tabId": tab_id,
                                            "paneId": pane_id,
                                            "name": if !sess_name.is_empty() { sess_name } else { label },
                                            "kind": sess_kind,
                                            "instanceId": sess_instance,
                                        }
                                    }));
                                }
                            }
                        }
                    }
                }
            }
        }
        Err(unavailable(
            "AgentTargetUnavailable",
            "the agent target is unavailable",
        ))
    })?;
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{out_val}").map_err(Failure::io)?;
    stdout.flush().map_err(Failure::io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use sodashitsu_agent_observation::Status;
    use uuid::Uuid;

    fn target() -> Request {
        Request::new(
            Uuid::from_u128(11),
            Uuid::from_u128(12),
            Uuid::from_u128(13),
        )
        .unwrap()
    }

    fn arguments() -> Vec<OsString> {
        let target = target();
        [
            "agent".to_owned(),
            "get".to_owned(),
            "--run".to_owned(),
            target.run_id().to_string(),
            "--pane".to_owned(),
            target.pane_id().to_string(),
            "--workspace".to_owned(),
            target.workspace_id().to_string(),
            "--url".to_owned(),
            "http://127.0.0.1:8000".to_owned(),
        ]
        .into_iter()
        .map(OsString::from)
        .collect()
    }

    #[test]
    fn agent_read_arguments_require_the_current_exact_target_and_an_allowed_origin() {
        let mut args = arguments();
        assert!(matches(&args));
        assert_eq!(Command::parse(&args).unwrap().target, target());
        let mut duplicate = args.clone();
        duplicate.extend([args[2].clone(), args[3].clone()]);
        assert!(Command::parse(&duplicate).is_err());
        args[3] = "0000".into();
        assert!(Command::parse(&args).is_err());
        let mut args = arguments();
        args[9] = "http://192.0.2.1:8080".into();
        assert!(Command::parse(&args).is_err());
        args[9] = "https://localhost:8080".into();
        args.extend(["--ca-file".into(), "relative.pem".into()]);
        assert!(Command::parse(&args).is_err());
    }

    #[test]
    fn agent_read_replies_reject_foreign_runs_duplicates_and_other_shapes() {
        let target = target();
        let observation = Reply::new(target, 100, Status::Unrecognized, None)
            .unwrap()
            .encode()
            .unwrap();
        assert_eq!(
            Read::Observation.response(&observation, target).unwrap(),
            observation
        );
        let mut usage = json!({"version":1,"workspace_id":target.workspace_id(),"pane_id":target.pane_id(),
            "run_id":target.run_id(),"status":"not_recorded","usage":null,"partial":false});
        assert!(
            Read::Usage
                .response(usage.to_string().as_bytes(), target)
                .is_ok()
        );
        assert!(
            Read::Subagents
                .response(usage.to_string().as_bytes(), target)
                .is_err()
        );
        usage["scanning"] = json!(true);
        assert!(
            Read::Usage
                .response(usage.to_string().as_bytes(), target)
                .is_err()
        );
        usage["updates_stopped"] = json!(false);
        assert!(
            Read::Usage
                .response(usage.to_string().as_bytes(), target)
                .is_ok()
        );
        usage["run_id"] = json!(Uuid::from_u128(99));
        assert!(
            Read::Usage
                .response(usage.to_string().as_bytes(), target)
                .is_err()
        );
        let mut subagents = json!({"version":1,"workspace_id":target.workspace_id(),"pane_id":target.pane_id(),
            "run_id":target.run_id(),"status":"unreported","count":null,"agents":[],
            "list_truncated":false,"count_incomplete":false,"report_revision":null});
        assert!(
            Read::Subagents
                .response(subagents.to_string().as_bytes(), target)
                .is_ok()
        );
        subagents["report_revision"] = json!(Uuid::from_u128(4));
        assert!(
            Read::Subagents
                .response(subagents.to_string().as_bytes(), target)
                .is_ok()
        );
        subagents["report_revision"] = json!("not-a-uuid");
        assert!(
            Read::Subagents
                .response(subagents.to_string().as_bytes(), target)
                .is_err()
        );
        subagents.as_object_mut().unwrap().remove("report_revision");
        assert!(
            Read::Subagents
                .response(subagents.to_string().as_bytes(), target)
                .is_err()
        );
        subagents["report_revision"] = json!(null);
        let repeated = format!(
            r#"{{"run_id":"{}",{}"#,
            target.run_id(),
            &subagents.to_string()[1..]
        );
        assert!(
            Read::Subagents
                .response(repeated.as_bytes(), target)
                .is_err()
        );
    }
}
