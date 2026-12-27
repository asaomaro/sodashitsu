//! Read the current local graph through the ordinary authenticated management socket.
use crate::{
    Failure, client,
    machines::Server,
    ws_client::{self, CallError, Method, Socket},
};
use reqwest::Url;
use serde::Serialize;
use serde_json::{Map, Value};
use sodashitsu_protocol::pane_invocation::parse_id;
use std::{
    collections::HashSet,
    ffi::OsString,
    fmt::Write as _,
    io::{self, Write as _},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::Instant;

pub(super) mod control;
mod wire;

use wire::{
    History, Id, Link, MAX_HISTORY, PaneKind, PaneSelection, Projection, Settings, Workspace,
};

const USAGE: &str = "Usage: sodactl graph show [--json] --url URL [--ca-file ABS]\n       sodactl graph history [LINE] [--limit N] [--json] --url URL [--ca-file ABS]";
const READ_TIME: Duration = Duration::from_secs(10);

enum Query {
    Show,
    History {
        line: Option<IdSelector>,
        limit: Option<usize>,
    },
}

pub(super) enum IdSelector {
    Exact(uuid::Uuid),
    Prefix(String),
}

struct Options {
    query: Query,
    json: bool,
    url: Url,
    ca_file: Option<PathBuf>,
}

impl IdSelector {
    pub(super) fn parse(raw: &str) -> Option<Self> {
        if let Some(id) = parse_id(raw) {
            return Some(Self::Exact(id));
        }
        if (4..36).contains(&raw.len())
            && raw.bytes().enumerate().all(|(index, byte)| {
                if matches!(index, 8 | 13 | 18 | 23) {
                    byte == b'-'
                } else {
                    byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
                }
            })
        {
            return Some(Self::Prefix(raw.to_owned()));
        }
        None
    }

    pub(super) fn matches(&self, id: uuid::Uuid) -> bool {
        match self {
            Self::Exact(expected) => *expected == id,
            Self::Prefix(prefix) => id.to_string().starts_with(prefix),
        }
    }
}

fn resolve_prefix(settings: &Settings, prefix: &str) -> Result<Id, Failure> {
    let mut matches = settings
        .links
        .iter()
        .filter(|link| link.id.0.to_string().starts_with(prefix));
    let first = matches.next().ok_or_else(|| Failure {
        name: "GraphLinkNotFound",
        message: "no current local line matches LINE".into(),
        code: 1,
    })?;
    if matches.next().is_some() {
        return Err(Failure {
            name: "GraphLinkAmbiguous",
            message: "more than one current local line matches LINE".into(),
            code: 1,
        });
    }
    Ok(first.id)
}

impl Options {
    fn parse(args: &[OsString]) -> Result<Self, Failure> {
        let invalid = || Failure::input(USAGE);
        let Some((command, args)) = args.split_first() else {
            return Err(invalid());
        };
        let history = match command.to_str() {
            Some("show") => false,
            Some("history") => true,
            _ => return Err(invalid()),
        };
        let mut url = None;
        let mut ca = None;
        let mut line = None;
        let mut limit = None;
        let mut json = false;
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--json") if !json => json = true,
                Some("--url") if url.is_none() => {
                    url = Some(
                        args.next()
                            .and_then(|value| value.to_str())
                            .ok_or_else(invalid)?,
                    );
                }
                Some("--ca-file") if ca.is_none() => {
                    ca = Some(Path::new(args.next().ok_or_else(invalid)?));
                }
                Some("--limit") if history && limit.is_none() => {
                    limit = Some(
                        args.next()
                            .and_then(|value| value.to_str())
                            .filter(|raw| raw.bytes().all(|byte| byte.is_ascii_digit()))
                            .and_then(|raw| raw.parse().ok())
                            .filter(|count| (1..=MAX_HISTORY).contains(count))
                            .ok_or_else(|| {
                                Failure::input("--limit must be an integer from 1 through 6400")
                            })?,
                    );
                }
                Some(raw) if history && line.is_none() && !raw.starts_with('-') => {
                    line = Some(IdSelector::parse(raw).ok_or_else(|| {
                        Failure::input(
                            "LINE must be a canonical UUID or a prefix of at least four characters",
                        )
                    })?);
                }
                _ => return Err(invalid()),
            }
        }
        let default_url = client::default_url();
        let (url, ca_file) = client::server(url.unwrap_or(&default_url), ca)?;
        let query = if history {
            Query::History { line, limit }
        } else {
            Query::Show
        };
        Ok(Self {
            query,
            json,
            url,
            ca_file,
        })
    }
}

#[derive(Serialize)]
struct Show {
    revision: u64,
    paused: bool,
    workspaces: Vec<Workspace>,
    links: Vec<Link>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    remote_nodes: Vec<wire::RemoteNode>,
}

impl Show {
    fn new(mut settings: Settings, projection: Projection) -> Self {
        let terminals: HashSet<_> = projection
            .workspaces
            .iter()
            .flat_map(|workspace| &workspace.tabs)
            .flat_map(|tab| &tab.panes)
            .filter(|pane| pane.kind == PaneKind::Terminal)
            .map(|pane| pane.pane_id)
            .collect();
        let remote_keys: HashSet<_> = settings.remote_nodes.iter().map(|node| node.key).collect();
        let valid_endpoint = |endpoint: &wire::Endpoint| match endpoint {
            wire::Endpoint::Local(id) => terminals.contains(id),
            wire::Endpoint::Remote { .. } => remote_keys.contains(endpoint),
        };
        settings
            .links
            .retain(|link| valid_endpoint(&link.from) && valid_endpoint(&link.to));
        Self {
            revision: settings.revision,
            paused: settings.paused,
            links: settings.links,
            workspaces: projection.workspaces,
            remote_nodes: settings.remote_nodes,
        }
    }

    fn table(&self) -> String {
        let mut table = format!(
            "revision={} graph={}\n",
            self.revision,
            activity(self.paused)
        );
        for workspace in &self.workspaces {
            let _ = writeln!(
                table,
                "workspace {} {}",
                workspace.workspace_id.0,
                quoted(&workspace.label)
            );
            for tab in &workspace.tabs {
                let _ = writeln!(table, "  tab {} {}", tab.tab_id.0, quoted(&tab.label));
                for pane in &tab.panes {
                    let state = match pane.kind {
                        PaneKind::App => "app",
                        PaneKind::Terminal if pane.run_id.is_none() => "stopped",
                        PaneKind::Terminal => {
                            pane.agent.as_ref().map_or("running", wire::Agent::name)
                        }
                    };
                    let _ = write!(table, "    pane {} {state}", pane.pane_id.0);
                    if let Some(label) = &pane.label {
                        let _ = write!(table, " {}", quoted(label));
                    }
                    table.push('\n');
                }
            }
        }
        for link in &self.links {
            let _ = writeln!(
                table,
                "line {} {} {} -> {} {} limit={}",
                link.id.0,
                link.kind(),
                link.from.display_label(),
                link.to.display_label(),
                activity(link.paused),
                link.limit
            );
        }
        table
    }
}

fn activity(paused: bool) -> &'static str {
    if paused { "paused" } else { "active" }
}

fn quoted(value: &str) -> String {
    let mut output = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            ch if ch.is_control()
                || matches!(ch, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}') =>
            {
                output.extend(ch.escape_default());
            }
            ch => output.push(ch),
        }
    }
    output.push('\"');
    output
}

fn history_table(history: &History) -> String {
    if history.runs.is_empty() {
        return "(no runs)\n".to_owned();
    }
    let mut table = String::from("at_ms (UTC)  line  result  reason or preview\n");
    for run in &history.runs {
        let _ = write!(
            table,
            "{}  {}  {}",
            run.at_ms,
            run.link_id.0,
            run.result.name()
        );
        if let Some(reason) = &run.reason {
            let _ = write!(table, "  {reason}");
        }
        if let Some(text) = &run.text {
            let preview = if text.chars().take(81).count() > 80 {
                let short: String = text.chars().take(79).chain(std::iter::once('…')).collect();
                quoted(&short)
            } else {
                quoted(text)
            };
            let _ = write!(table, "  {preview}");
        }
        table.push('\n');
    }
    table
}

fn invalid_reply() -> Failure {
    Failure {
        name: "NetworkError",
        message: "server returned invalid graph data".into(),
        code: 1,
    }
}

fn call_error(error: CallError) -> Failure {
    match error {
        CallError::Rejected(code) if code == "authentication_required" => client::unauthorized(),
        CallError::InvalidReply => invalid_reply(),
        _ => client::network(),
    }
}

async fn projection(socket: &mut Socket, deadline: Instant) -> Result<Projection, Failure> {
    let reply = socket
        .call(Method::GraphRead, Value::Null, deadline)
        .await
        .map_err(call_error)?;
    Projection::decode(reply).ok_or_else(invalid_reply)
}

pub(super) async fn current_terminal(
    socket: &mut Socket,
    selector: &IdSelector,
    deadline: Instant,
) -> Result<sodashitsu_agent_observation::Request, Failure> {
    projection(socket, deadline)
        .await?
        .terminal(selector, PaneSelection::Terminals)
}

pub(super) async fn current_fork_source(
    socket: &mut Socket,
    selector: &IdSelector,
    deadline: Instant,
) -> Result<sodashitsu_agent_observation::Request, Failure> {
    projection(socket, deadline)
        .await?
        .terminal(selector, PaneSelection::AllPanes)
}

pub(super) async fn current_candidates(
    socket: &mut Socket,
    deadline: Instant,
) -> Result<Vec<(uuid::Uuid, sodashitsu_agent_observation::Request)>, Failure> {
    let projection = projection(socket, deadline).await?;
    let mut result = Vec::new();
    for workspace in &projection.workspaces {
        for tab in &workspace.tabs {
            for pane in &tab.panes {
                if pane.kind == PaneKind::Terminal {
                    if let Some(run) = pane.run_id {
                        let target = sodashitsu_agent_observation::Request::new(
                            workspace.workspace_id.0,
                            pane.pane_id.0,
                            run.0,
                        )
                        .map_err(|_| invalid_reply())?;
                        result.push((tab.tab_id.0, target));
                    }
                }
            }
        }
    }
    Ok(result)
}

async fn settings(socket: &mut Socket, deadline: Instant) -> Result<Settings, Failure> {
    let reply = socket
        .call(Method::GraphLinksGet, Value::Null, deadline)
        .await
        .map_err(call_error)?;
    Settings::decode(reply).ok_or_else(invalid_reply)
}

fn format_result<T: Serialize>(
    json: bool,
    result: &T,
    table: impl FnOnce() -> String,
) -> Result<String, Failure> {
    if json {
        let mut encoded = serde_json::to_string(result).map_err(|_| invalid_reply())?;
        encoded.push('\n');
        Ok(encoded)
    } else {
        Ok(table())
    }
}

async fn fetch(options: Options) -> Result<String, Failure> {
    let server = Server::connect(options.url, options.ca_file).await?;
    let request = server.request(reqwest::Method::GET, "api/v1/ws")?;
    let mut socket = ws_client::Socket::connect(request, &server.origin()).await?;
    let deadline = Instant::now() + READ_TIME;
    match options.query {
        Query::Show => {
            let settings = settings(&mut socket, deadline).await?;
            let projection = projection(&mut socket, deadline).await?;
            let show = Show::new(settings, projection);
            format_result(options.json, &show, || show.table())
        }
        Query::History { line, limit } => {
            let link = match line {
                Some(IdSelector::Exact(id)) => Some(Id(id)),
                Some(IdSelector::Prefix(prefix)) => Some(resolve_prefix(
                    &settings(&mut socket, deadline).await?,
                    &prefix,
                )?),
                None => None,
            };
            let mut filters = Map::new();
            if let Some(id) = link {
                filters.insert("link_id".into(), Value::String(id.0.to_string()));
            }
            if let Some(limit) = limit {
                filters.insert("limit".into(), Value::from(limit));
            }
            let reply = socket
                .call(Method::GraphHistory, Value::Object(filters), deadline)
                .await
                .map_err(call_error)?;
            let history = History::decode(reply, link, limit.unwrap_or(MAX_HISTORY))
                .ok_or_else(invalid_reply)?;
            format_result(options.json, &history, || history_table(&history))
        }
    }
}

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let output = if matches!(args, [option] if option == "--help") {
        format!("{USAGE}\n{}\n", control::USAGE)
    } else {
        let parsed = Options::parse(args)?;
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(Failure::io)?
            .block_on(fetch(parsed))?
    };
    let mut stdout = io::stdout().lock();
    stdout.write_all(output.as_bytes()).map_err(Failure::io)?;
    stdout.flush().map_err(Failure::io)
}

#[cfg(test)]
mod tests;
