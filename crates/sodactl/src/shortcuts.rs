//! Standalone CLI convenience subcommands (`tab`, `pane`, `assistant`, `attach`)
//! matching the TypeScript `packages/cli` surface.

use super::{Failure, client};
use reqwest::header;
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};
use uuid::Uuid;

const USAGE: &str = "\
Usage:
  sodactl tab list --url URL [--ca-file ABS] [--machine UUID]
  sodactl tab create WORKSPACE_UUID [--label LABEL] --url URL [--ca-file ABS]
  sodactl tab close TAB_UUID --url URL [--ca-file ABS]
  sodactl tab rename TAB_UUID LABEL --url URL [--ca-file ABS]
  sodactl pane list|current --url URL [--ca-file ABS]
  sodactl pane status|start|close|read|observe|attach PANE_UUID [--follow] --url URL [--ca-file ABS]
  sodactl pane send|input|run|control PANE_UUID TEXT --url URL [--ca-file ABS]
  sodactl pane report-metadata PANE_UUID [JSON] [--source NAME] [--ttl SECONDS] [--clear] [--clear-token TOKEN] [--url URL] [--ca-file ABS]
  sodactl workspace report-metadata WORKSPACE_UUID [JSON] [--source NAME] [--ttl SECONDS] [--clear] [--clear-token TOKEN] [--url URL] [--ca-file ABS]
  sodactl session dump|watch --url URL [--ca-file ABS]
  sodactl watch --url URL [--ca-file ABS]   (alias for `sodactl session watch`)
  sodactl machine connections|invite|delegations|request-delegation|confirm-delegation|stop-delegation|pairing-requests|approve-pairing|reject-pairing ...
  sodactl work requests|accept|reject ...
  sodactl notification list|test --url URL [--ca-file ABS]
  sodactl assistant status|enable|disable|ensure|stop --url URL [--ca-file ABS]
  sodactl desktop status|init|audio|checkpoints|monitors|identity|region|native-helper|mcp --url URL [--ca-file ABS]
  sodactl worktree list|create|remove ... --url URL [--ca-file ABS]
  sodactl attach [--tab UUID | --pane UUID] --url URL
  sodactl exec ...   (alias for `sodactl work exec ...`)";

pub(super) fn matches(args: &[OsString]) -> bool {
    let Some(first) = args.first().and_then(|a| a.to_str()) else {
        return false;
    };
    match first {
        "snapshot" | "watch" | "tab" | "notification" | "assistant" | "desktop" | "worktree"
        | "attach" => true,
        "machine" => args.get(1).and_then(|a| a.to_str()).is_some_and(|sub| {
            matches!(
                sub,
                "connections"
                    | "invite"
                    | "delegations"
                    | "request-delegation"
                    | "confirm-delegation"
                    | "stop-delegation"
                    | "revoke-delegation"
                    | "pairing-requests"
                    | "approve-pairing"
                    | "reject-pairing"
            )
        }),
        "work" => args.get(1).and_then(|a| a.to_str()).is_some_and(|sub| {
            matches!(
                sub,
                "requests"
                    | "accept"
                    | "reject"
                    | "claim"
                    | "poll"
                    | "finish"
                    | "file-transfer"
                    | "agent-terminal"
            )
        }),
        "session" => args
            .get(1)
            .and_then(|a| a.to_str())
            .is_some_and(|sub| matches!(sub, "dump" | "watch")),
        "workspace" => args
            .get(1)
            .and_then(|a| a.to_str())
            .is_some_and(|sub| sub == "report-metadata"),
        "pane" => {
            let sub = args.get(1).and_then(|a| a.to_str()).unwrap_or("");
            if sub == "--help" || sub == "-h" {
                return true;
            }
            if sub == "info" || args.iter().any(|a| a == "--current" || a == "--machine") {
                return false;
            }
            matches!(
                sub,
                "list"
                    | "current"
                    | "status"
                    | "start"
                    | "close"
                    | "read"
                    | "observe"
                    | "attach"
                    | "report-metadata"
                    | "send"
                    | "input"
                    | "run"
                    | "control"
                    | "split"
            )
        }
        _ => false,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Parsed {
    Help,
    TabList {
        url: String,
        ca: Option<PathBuf>,
    },
    TabCreate {
        workspace: Uuid,
        label: Option<String>,
        url: String,
        ca: Option<PathBuf>,
    },
    TabClose {
        tab: Uuid,
        url: String,
        ca: Option<PathBuf>,
    },
    TabRename {
        tab: Uuid,
        label: String,
        url: String,
        ca: Option<PathBuf>,
    },
    PaneList {
        url: String,
        ca: Option<PathBuf>,
    },
    PaneCurrent {
        url: String,
        ca: Option<PathBuf>,
    },
    PaneStatus {
        pane: Uuid,
        url: String,
        ca: Option<PathBuf>,
    },
    PaneStart {
        pane: Uuid,
        url: String,
        ca: Option<PathBuf>,
    },
    PaneClose {
        pane: Uuid,
        url: String,
        ca: Option<PathBuf>,
    },
    PaneRead {
        pane: Uuid,
        raw: bool,
        follow: bool,
        lines: Option<usize>,
        url: String,
        ca: Option<PathBuf>,
    },
    MachineExtra {
        method: &'static str,
        path: String,
        body: Option<Value>,
        out_file: Option<PathBuf>,
        url: String,
        ca: Option<PathBuf>,
    },
    WorkExtra {
        method: &'static str,
        path: String,
        body: Option<Value>,
        url: String,
        ca: Option<PathBuf>,
    },
    PaneObserve {
        pane: Uuid,
        url: String,
        ca: Option<PathBuf>,
    },
    PaneReportMetadata {
        pane: Uuid,
        payload: Option<String>,
        source: Option<String>,
        ttl_seconds: Option<u64>,
        clear: bool,
        clear_token: Option<String>,
        url: String,
        ca: Option<PathBuf>,
    },
    WorkspaceReportMetadata {
        workspace: Uuid,
        payload: Option<String>,
        source: Option<String>,
        ttl_seconds: Option<u64>,
        clear: bool,
        clear_token: Option<String>,
        url: String,
        ca: Option<PathBuf>,
    },
    PaneSplit {
        pane: Uuid,
        direction: String,
        url: String,
        ca: Option<PathBuf>,
    },
    PaneSend {
        pane: Uuid,
        text: String,
        append_cr: bool,
        url: String,
        ca: Option<PathBuf>,
    },
    SessionDump {
        url: String,
        ca: Option<PathBuf>,
    },
    SessionWatch {
        url: String,
        ca: Option<PathBuf>,
    },
    NotificationList {
        url: String,
        ca: Option<PathBuf>,
    },
    NotificationTest {
        url: String,
        ca: Option<PathBuf>,
    },
    AssistantGet {
        url: String,
        ca: Option<PathBuf>,
    },
    AssistantSet {
        enabled: bool,
        url: String,
        ca: Option<PathBuf>,
    },
    AssistantEnsure {
        url: String,
        ca: Option<PathBuf>,
    },
    AssistantStop {
        url: String,
        ca: Option<PathBuf>,
    },
    DesktopEndpointStatus {
        url: String,
        ca: Option<PathBuf>,
    },
    DesktopEndpointInit {
        url: String,
        ca: Option<PathBuf>,
    },
    DesktopNativeHelper {
        action: String,
        viewer_id: String,
        url: String,
        ca: Option<PathBuf>,
    },
    DesktopExtra {
        route: &'static str,
        url: String,
        ca: Option<PathBuf>,
    },
    WorktreeList {
        path: String,
        url: String,
        ca: Option<PathBuf>,
    },
    WorktreeCreate {
        repo_path: String,
        branch: String,
        base_branch: Option<String>,
        url: String,
        ca: Option<PathBuf>,
    },
    WorktreeRemove {
        path: String,
        force: bool,
        url: String,
        ca: Option<PathBuf>,
    },
    Attach {
        url: String,
        tab: Option<Uuid>,
        pane: Option<Uuid>,
    },
}

fn default_url_from_env() -> String {
    client::default_url()
}

fn parse_url_and_ca(rest: &[OsString]) -> Result<(String, Option<PathBuf>), Failure> {
    let opts = client::option_pairs(rest, || Failure::input(USAGE))?;
    if opts.contains_key("--machine") {
        return Err(Failure::input(
            "--machine is not supported for this local shortcut subcommand",
        ));
    }
    let url = opts
        .get("--url")
        .and_then(|v| v.to_str())
        .map(str::to_owned)
        .unwrap_or_else(default_url_from_env);
    let ca = opts.get("--ca-file").map(|v| PathBuf::from(*v));
    for key in opts.keys() {
        if !matches!(*key, "--url" | "--ca-file") {
            return Err(Failure::input(USAGE));
        }
    }
    Ok((url, ca))
}

fn parse_report_metadata_args(
    rest: &[OsString],
) -> Result<
    (
        Option<String>,
        Option<String>,
        Option<u64>,
        bool,
        Option<String>,
        String,
        Option<PathBuf>,
    ),
    Failure,
> {
    let mut payload: Option<String> = None;
    let mut extra_tokens: Vec<(String, String)> = Vec::new();
    let mut extra_seq: Option<u64> = None;
    let mut source: Option<String> = None;
    let mut ttl_seconds: Option<u64> = None;
    let mut clear = false;
    let mut clear_token: Option<String> = None;
    let mut remaining = Vec::new();
    let mut i = 0usize;
    while i < rest.len() {
        match rest[i].to_str() {
            Some("--source") => {
                source = Some(
                    rest.get(i + 1)
                        .and_then(|v| v.to_str())
                        .ok_or_else(|| Failure::input("--source requires a value"))?
                        .to_owned(),
                );
                i += 2;
            }
            Some("--ttl") => {
                ttl_seconds = Some(
                    rest.get(i + 1)
                        .and_then(|v| v.to_str())
                        .and_then(|s| s.parse::<u64>().ok())
                        .ok_or_else(|| Failure::input("--ttl requires integer seconds"))?,
                );
                i += 2;
            }
            Some("--ttl-ms") => {
                let ms = rest
                    .get(i + 1)
                    .and_then(|v| v.to_str())
                    .and_then(|s| s.parse::<u64>().ok())
                    .ok_or_else(|| Failure::input("--ttl-ms requires integer milliseconds"))?;
                ttl_seconds = Some(ms.div_ceil(1000).max(1));
                i += 2;
            }
            Some("--token") => {
                let pair = rest
                    .get(i + 1)
                    .and_then(|v| v.to_str())
                    .ok_or_else(|| Failure::input("--token requires KEY=VALUE"))?;
                let (k, v) = pair
                    .split_once('=')
                    .ok_or_else(|| Failure::input("--token requires KEY=VALUE"))?;
                extra_tokens.push((k.to_owned(), v.to_owned()));
                i += 2;
            }
            Some("--seq") => {
                let seq = rest
                    .get(i + 1)
                    .and_then(|v| v.to_str())
                    .and_then(|s| s.parse::<u64>().ok())
                    .ok_or_else(|| Failure::input("--seq requires integer"))?;
                extra_seq = Some(seq);
                i += 2;
            }
            Some("--clear") => {
                clear = true;
                i += 1;
            }
            Some("--clear-token") => {
                clear_token = Some(
                    rest.get(i + 1)
                        .and_then(|v| v.to_str())
                        .ok_or_else(|| Failure::input("--clear-token requires a value"))?
                        .to_owned(),
                );
                i += 2;
            }
            Some("--url" | "--ca-file") => {
                let Some(val) = rest.get(i + 1) else {
                    return Err(Failure::input(USAGE));
                };
                remaining.push(rest[i].clone());
                remaining.push(val.clone());
                i += 2;
            }
            Some(s) if !s.starts_with("--") && payload.is_none() => {
                payload = Some(s.to_owned());
                i += 1;
            }
            _ => {
                remaining.push(rest[i].clone());
                i += 1;
            }
        }
    }
    if !extra_tokens.is_empty() || extra_seq.is_some() {
        let mut obj = match payload.as_deref() {
            Some(raw) => match serde_json::from_str::<Value>(raw) {
                Ok(Value::Object(map)) => map,
                _ => return Err(Failure::input("metadata payload must be a JSON object")),
            },
            None => serde_json::Map::new(),
        };
        for (k, v) in extra_tokens {
            obj.insert(k, Value::String(v));
        }
        if let Some(seq) = extra_seq {
            obj.insert("seq".into(), json!(seq));
        }
        payload = Some(Value::Object(obj).to_string());
    }
    if !clear && payload.is_none() {
        return Err(Failure::input("JSON payload or --clear is required"));
    }
    let (url, ca) = parse_url_and_ca(&remaining)?;
    Ok((payload, source, ttl_seconds, clear, clear_token, url, ca))
}

fn build_report_metadata_body(
    id_field: &str,
    id: Uuid,
    payload: Option<&str>,
    source: Option<&str>,
    ttl_seconds: Option<u64>,
    clear: bool,
    clear_token: Option<&str>,
) -> Value {
    let mut map = serde_json::Map::new();
    map.insert(id_field.into(), Value::String(id.to_string()));
    if let Some(s) = source {
        map.insert("source".into(), Value::String(s.to_owned()));
    }
    if let Some(ttl) = ttl_seconds {
        map.insert("ttlSeconds".into(), json!(ttl));
    }
    if clear {
        map.insert("clear".into(), Value::Bool(true));
    }
    if let Some(tok) = clear_token {
        map.insert("clearToken".into(), Value::String(tok.to_owned()));
    }
    if let Some(raw) = payload {
        let data: Value = serde_json::from_str(raw).unwrap_or_else(|_| json!({ "raw": raw }));
        map.insert("metadata".into(), data);
    }
    Value::Object(map)
}

fn parse(args: &[OsString]) -> Result<Parsed, Failure> {
    let cmd = args
        .first()
        .and_then(|a| a.to_str())
        .ok_or_else(|| Failure::input(USAGE))?;
    let rest = &args[1..];
    if rest.iter().any(|a| a == "--help" || a == "-h") {
        return Ok(Parsed::Help);
    }
    match cmd {
        "snapshot" => {
            let (url, ca) = parse_url_and_ca(rest)?;
            Ok(Parsed::SessionDump { url, ca })
        }
        "watch" => {
            let (url, ca) = parse_url_and_ca(rest)?;
            Ok(Parsed::SessionWatch { url, ca })
        }
        "machine" => {
            let sub = rest
                .first()
                .and_then(|a| a.to_str())
                .ok_or_else(|| Failure::input(USAGE))?;
            let (method, path, body, tail): (&'static str, String, Option<Value>, &[OsString]) =
                match sub {
                    "connections" | "delegations" => (
                        "GET",
                        "api/v1/machines/reverse-connections".into(),
                        None,
                        &rest[1..],
                    ),
                    "invite" => ("POST", "api/v1/machines/invite".into(), Some(json!({})), &rest[1..]),
                    "pairing-requests" => (
                        "GET",
                        "api/v1/machines/pairing-requests".into(),
                        None,
                        &rest[1..],
                    ),
                    "approve-pairing" => {
                        let id = rest
                            .get(1)
                            .and_then(|a| a.to_str())
                            .ok_or_else(|| Failure::input("REQUEST_ID is required"))?;
                        (
                            "POST",
                            "api/v1/machines/pairing-requests/approve".into(),
                            Some(json!({ "requestId": id })),
                            &rest[2..],
                        )
                    }
                    "reject-pairing" => {
                        let id = rest
                            .get(1)
                            .and_then(|a| a.to_str())
                            .ok_or_else(|| Failure::input("REQUEST_ID is required"))?;
                        (
                            "POST",
                            "api/v1/machines/pairing-requests/reject".into(),
                            Some(json!({ "requestId": id })),
                            &rest[2..],
                        )
                    }
                    "request-delegation" => {
                        if rest.get(1).and_then(|a| a.to_str()) == Some("--invitation") {
                            (
                                "POST",
                                "api/v1/machines/delegations/request".into(),
                                None,
                                &rest[1..],
                            )
                        } else {
                            let target = rest
                                .get(1)
                                .and_then(|a| a.to_str())
                                .ok_or_else(|| Failure::input("TARGET_URL is required"))?;
                            (
                                "POST",
                                "api/v1/machines/delegations/request".into(),
                                Some(json!({ "url": target })),
                                &rest[2..],
                            )
                        }
                    }
                    "confirm-delegation" => {
                        let code = rest
                            .get(1)
                            .and_then(|a| a.to_str())
                            .ok_or_else(|| Failure::input("CODE is required"))?;
                        (
                            "POST",
                            "api/v1/machines/delegations/confirm".into(),
                            Some(json!({ "code": code })),
                            &rest[2..],
                        )
                    }
                    "stop-delegation" | "revoke-delegation" => {
                        let id = rest
                            .get(1)
                            .and_then(|a| a.to_str())
                            .ok_or_else(|| Failure::input("DELEGATION_ID is required"))?;
                        (
                            "POST",
                            "api/v1/machines/delegations/revoke".into(),
                            Some(json!({ "id": id })),
                            &rest[2..],
                        )
                    }
                    _ => return Err(Failure::input(USAGE)),
                };
            let mut out_file: Option<PathBuf> = None;
            let mut invite_file: Option<PathBuf> = None;
            let mut filtered_tail = Vec::new();
            let mut ti = 0usize;
            while ti < tail.len() {
                match tail[ti].to_str() {
                    Some("--out") => {
                        let Some(p) = tail.get(ti + 1) else {
                            return Err(Failure::input("--out requires a path"));
                        };
                        out_file = Some(PathBuf::from(p));
                        ti += 2;
                    }
                    Some("--invitation") => {
                        let Some(p) = tail.get(ti + 1) else {
                            return Err(Failure::input("--invitation requires a path"));
                        };
                        invite_file = Some(PathBuf::from(p));
                        ti += 2;
                    }
                    _ => {
                        filtered_tail.push(tail[ti].clone());
                        ti += 1;
                    }
                }
            }
            let body = if let Some(inv_path) = invite_file {
                let raw = std::fs::read_to_string(&inv_path)
                    .map_err(|e| Failure::input(format!("failed to read invitation file: {e}")))?;
                let parsed: Value = serde_json::from_str(&raw)
                    .unwrap_or_else(|_| json!({ "invitation": raw.trim() }));
                Some(parsed)
            } else {
                body
            };
            let (url, ca) = parse_url_and_ca(&filtered_tail)?;
            Ok(Parsed::MachineExtra {
                method,
                path,
                body,
                out_file,
                url,
                ca,
            })
        }
        "work" => {
            let sub = rest
                .first()
                .and_then(|a| a.to_str())
                .ok_or_else(|| Failure::input(USAGE))?;
            let (method, path, body, tail): (&'static str, String, Option<Value>, &[OsString]) =
                match sub {
                    "requests" => ("GET", "api/v1/work/agent-requests".into(), None, &rest[1..]),
                    "accept" => {
                        let id = rest
                            .get(1)
                            .and_then(|a| a.to_str())
                            .ok_or_else(|| Failure::input("REQUEST_ID is required"))?;
                        (
                            "POST",
                            "api/v1/work/agent-launch".into(),
                            Some(json!({ "id": id })),
                            &rest[2..],
                        )
                    }
                    "reject" => {
                        let id = rest
                            .get(1)
                            .and_then(|a| a.to_str())
                            .ok_or_else(|| Failure::input("REQUEST_ID is required"))?;
                        (
                            "POST",
                            "api/v1/work/agent-reject".into(),
                            Some(json!({ "id": id })),
                            &rest[2..],
                        )
                    }
                    "claim" => {
                        let id = rest
                            .get(1)
                            .and_then(|a| a.to_str())
                            .ok_or_else(|| Failure::input("REQUEST_ID is required"))?;
                        (
                            "POST",
                            "api/v1/work/agent/claim".into(),
                            Some(json!({ "id": id })),
                            &rest[2..],
                        )
                    }
                    "poll" => (
                        "POST",
                        "api/v1/work/agent/poll".into(),
                        Some(json!({})),
                        &rest[1..],
                    ),
                    "finish" => {
                        let id = rest
                            .get(1)
                            .and_then(|a| a.to_str())
                            .ok_or_else(|| Failure::input("REQUEST_ID is required"))?;
                        (
                            "POST",
                            "api/v1/work/agent/finish".into(),
                            Some(json!({ "id": id, "status": "completed" })),
                            &rest[2..],
                        )
                    }
                    "file-transfer" => {
                        let path_arg = rest
                            .get(1)
                            .and_then(|a| a.to_str())
                            .ok_or_else(|| Failure::input("PATH is required"))?;
                        (
                            "POST",
                            "api/v1/work/file-transfer".into(),
                            Some(json!({ "path": path_arg })),
                            &rest[2..],
                        )
                    }
                    "agent-terminal" => {
                        let action = rest
                            .get(1)
                            .and_then(|a| a.to_str())
                            .ok_or_else(|| Failure::input("ACTION is required"))?;
                        (
                            "POST",
                            "api/v1/work/agent-terminal".into(),
                            Some(json!({ "action": action })),
                            &rest[2..],
                        )
                    }
                    _ => return Err(Failure::input(USAGE)),
                };
            let (url, ca) = parse_url_and_ca(tail)?;
            Ok(Parsed::WorkExtra {
                method,
                path,
                body,
                url,
                ca,
            })
        }
        "tab" => {
            let sub = rest
                .first()
                .and_then(|a| a.to_str())
                .ok_or_else(|| Failure::input(USAGE))?;
            match sub {
                "list" => {
                    let (url, ca) = parse_url_and_ca(&rest[1..])?;
                    Ok(Parsed::TabList { url, ca })
                }
                "create" => {
                    let (workspace, opt_slice) = if rest
                        .get(1)
                        .and_then(|a| a.to_str())
                        .is_some_and(|s| !s.starts_with("--"))
                    {
                        let raw_ws = rest[1].to_str().unwrap_or("");
                        let ws = Uuid::parse_str(raw_ws)
                            .map_err(|_| Failure::input("invalid WORKSPACE_UUID"))?;
                        (Some(ws), &rest[2..])
                    } else {
                        (None, &rest[1..])
                    };
                    let opts = client::option_pairs(opt_slice, || Failure::input(USAGE))?;
                    for key in opts.keys() {
                        if !matches!(*key, "--workspace" | "--label" | "--url" | "--ca-file") {
                            return Err(Failure::input(USAGE));
                        }
                    }
                    let workspace = match workspace {
                        Some(w) => w,
                        None => {
                            let raw_ws = opts
                                .get("--workspace")
                                .and_then(|v| v.to_str())
                                .ok_or_else(|| Failure::input("WORKSPACE_UUID is required"))?;
                            Uuid::parse_str(raw_ws)
                                .map_err(|_| Failure::input("invalid WORKSPACE_UUID"))?
                        }
                    };
                    let url = opts
                        .get("--url")
                        .and_then(|v| v.to_str())
                        .map(str::to_owned)
                        .unwrap_or_else(default_url_from_env);
                    let ca = opts.get("--ca-file").map(|v| PathBuf::from(*v));
                    let label = opts
                        .get("--label")
                        .and_then(|v| v.to_str())
                        .map(str::to_owned);
                    Ok(Parsed::TabCreate {
                        workspace,
                        label,
                        url,
                        ca,
                    })
                }
                "close" => {
                    let raw_id = rest
                        .get(1)
                        .and_then(|a| a.to_str())
                        .ok_or_else(|| Failure::input("TAB_UUID is required"))?;
                    let tab =
                        Uuid::parse_str(raw_id).map_err(|_| Failure::input("invalid TAB_UUID"))?;
                    let (url, ca) = parse_url_and_ca(&rest[2..])?;
                    Ok(Parsed::TabClose { tab, url, ca })
                }
                "rename" => {
                    let raw_id = rest
                        .get(1)
                        .and_then(|a| a.to_str())
                        .ok_or_else(|| Failure::input("TAB_UUID is required"))?;
                    let tab =
                        Uuid::parse_str(raw_id).map_err(|_| Failure::input("invalid TAB_UUID"))?;
                    let label = rest
                        .get(2)
                        .and_then(|a| a.to_str())
                        .ok_or_else(|| Failure::input("LABEL is required"))?
                        .to_owned();
                    let (url, ca) = parse_url_and_ca(&rest[3..])?;
                    Ok(Parsed::TabRename {
                        tab,
                        label,
                        url,
                        ca,
                    })
                }
                _ => Err(Failure::input(USAGE)),
            }
        }
        "workspace" => {
            let sub = rest
                .first()
                .and_then(|a| a.to_str())
                .ok_or_else(|| Failure::input(USAGE))?;
            if sub != "report-metadata" {
                return Err(Failure::input(USAGE));
            }
            let raw_id = rest
                .get(1)
                .and_then(|a| a.to_str())
                .ok_or_else(|| Failure::input("WORKSPACE_UUID is required"))?;
            let workspace =
                Uuid::parse_str(raw_id).map_err(|_| Failure::input("invalid WORKSPACE_UUID"))?;
            let (payload, source, ttl_seconds, clear, clear_token, url, ca) =
                parse_report_metadata_args(&rest[2..])?;
            Ok(Parsed::WorkspaceReportMetadata {
                workspace,
                payload,
                source,
                ttl_seconds,
                clear,
                clear_token,
                url,
                ca,
            })
        }
        "pane" => {
            let sub = rest
                .first()
                .and_then(|a| a.to_str())
                .ok_or_else(|| Failure::input(USAGE))?;
            match sub {
                "list" => {
                    let (url, ca) = parse_url_and_ca(&rest[1..])?;
                    Ok(Parsed::PaneList { url, ca })
                }
                "current" => {
                    let (url, ca) = parse_url_and_ca(&rest[1..])?;
                    Ok(Parsed::PaneCurrent { url, ca })
                }
                "attach" => {
                    let raw_id = rest
                        .get(1)
                        .and_then(|a| a.to_str())
                        .ok_or_else(|| Failure::input("PANE_UUID is required"))?;
                    let pane =
                        Uuid::parse_str(raw_id).map_err(|_| Failure::input("invalid PANE_UUID"))?;
                    let (url, _ca) = parse_url_and_ca(&rest[2..])?;
                    Ok(Parsed::Attach {
                        tab: None,
                        pane: Some(pane),
                        url,
                    })
                }
                "read" => {
                    let raw_id = rest
                        .get(1)
                        .and_then(|a| a.to_str())
                        .ok_or_else(|| Failure::input("PANE_UUID is required"))?;
                    let pane =
                        Uuid::parse_str(raw_id).map_err(|_| Failure::input("invalid PANE_UUID"))?;
                    let mut raw = false;
                    let mut follow = false;
                    let mut lines: Option<usize> = None;
                    let mut filtered = Vec::new();
                    let mut i = 2usize;
                    while i < rest.len() {
                        match rest[i].to_str() {
                            Some("--raw") => {
                                raw = true;
                                i += 1;
                            }
                            Some("--follow" | "-f") => {
                                follow = true;
                                i += 1;
                            }
                            Some("--lines") => {
                                let n = rest
                                    .get(i + 1)
                                    .and_then(|s| s.to_str())
                                    .and_then(|s| s.parse::<usize>().ok())
                                    .ok_or_else(|| Failure::input("--lines requires integer"))?;
                                lines = Some(n);
                                i += 2;
                            }
                            _ => {
                                filtered.push(rest[i].clone());
                                i += 1;
                            }
                        }
                    }
                    let (url, ca) = parse_url_and_ca(&filtered)?;
                    Ok(Parsed::PaneRead {
                        pane,
                        raw,
                        follow,
                        lines,
                        url,
                        ca,
                    })
                }
                "status" | "start" | "close" | "observe" => {
                    let raw_id = rest
                        .get(1)
                        .and_then(|a| a.to_str())
                        .ok_or_else(|| Failure::input("PANE_UUID is required"))?;
                    let pane =
                        Uuid::parse_str(raw_id).map_err(|_| Failure::input("invalid PANE_UUID"))?;
                    let (url, ca) = parse_url_and_ca(&rest[2..])?;
                    match sub {
                        "start" => Ok(Parsed::PaneStart { pane, url, ca }),
                        "close" => Ok(Parsed::PaneClose { pane, url, ca }),
                        "observe" => Ok(Parsed::PaneObserve { pane, url, ca }),
                        _ => Ok(Parsed::PaneStatus { pane, url, ca }),
                    }
                }
                "report-metadata" => {
                    let raw_id = rest
                        .get(1)
                        .and_then(|a| a.to_str())
                        .ok_or_else(|| Failure::input("PANE_UUID is required"))?;
                    let pane =
                        Uuid::parse_str(raw_id).map_err(|_| Failure::input("invalid PANE_UUID"))?;
                    let (payload, source, ttl_seconds, clear, clear_token, url, ca) =
                        parse_report_metadata_args(&rest[2..])?;
                    Ok(Parsed::PaneReportMetadata {
                        pane,
                        payload,
                        source,
                        ttl_seconds,
                        clear,
                        clear_token,
                        url,
                        ca,
                    })
                }
                "split" => {
                    let raw_id = rest
                        .get(1)
                        .and_then(|a| a.to_str())
                        .ok_or_else(|| Failure::input("PANE_UUID is required"))?;
                    let pane =
                        Uuid::parse_str(raw_id).map_err(|_| Failure::input("invalid PANE_UUID"))?;
                    let opts = client::option_pairs(&rest[2..], || Failure::input(USAGE))?;
                    for key in opts.keys() {
                        if !matches!(*key, "--direction" | "--url" | "--ca-file") {
                            return Err(Failure::input(USAGE));
                        }
                    }
                    let direction = opts
                        .get("--direction")
                        .and_then(|v| v.to_str())
                        .unwrap_or("right")
                        .to_owned();
                    let url = opts
                        .get("--url")
                        .and_then(|v| v.to_str())
                        .map(str::to_owned)
                        .unwrap_or_else(default_url_from_env);
                    let ca = opts.get("--ca-file").map(|v| PathBuf::from(*v));
                    Ok(Parsed::PaneSplit {
                        pane,
                        direction,
                        url,
                        ca,
                    })
                }
                "send" | "input" | "run" | "control" => {
                    let raw_id = rest
                        .get(1)
                        .and_then(|a| a.to_str())
                        .ok_or_else(|| Failure::input("PANE_UUID is required"))?;
                    let pane =
                        Uuid::parse_str(raw_id).map_err(|_| Failure::input("invalid PANE_UUID"))?;
                    let raw_text = rest
                        .get(2)
                        .and_then(|a| a.to_str())
                        .ok_or_else(|| Failure::input("TEXT is required"))?;
                    let (text, append_cr) = if sub == "control" {
                        let ctrl = match raw_text.to_ascii_lowercase().as_str() {
                            "c" | "ctrl-c" | "ctrl+c" | "^c" => "\x03".to_owned(),
                            "d" | "ctrl-d" | "ctrl+d" | "^d" => "\x04".to_owned(),
                            "z" | "ctrl-z" | "ctrl+z" | "^z" => "\x1a".to_owned(),
                            "l" | "ctrl-l" | "ctrl+l" | "^l" => "\x0c".to_owned(),
                            "esc" | "escape" => "\x1b".to_owned(),
                            "enter" | "return" | "cr" => "\r".to_owned(),
                            "tab" => "\t".to_owned(),
                            _ => raw_text.to_owned(),
                        };
                        (ctrl, false)
                    } else if sub == "run" {
                        (raw_text.to_owned(), true)
                    } else {
                        (raw_text.to_owned(), false)
                    };
                    let (url, ca) = parse_url_and_ca(&rest[3..])?;
                    Ok(Parsed::PaneSend {
                        pane,
                        text,
                        append_cr,
                        url,
                        ca,
                    })
                }
                _ => Err(Failure::input(USAGE)),
            }
        }
        "notification" => {
            let sub = rest
                .first()
                .and_then(|a| a.to_str())
                .ok_or_else(|| Failure::input(USAGE))?;
            let (url, ca) = parse_url_and_ca(&rest[1..])?;
            match sub {
                "list" => Ok(Parsed::NotificationList { url, ca }),
                "test" => Ok(Parsed::NotificationTest { url, ca }),
                _ => Err(Failure::input(USAGE)),
            }
        }
        "session" => {
            let sub = rest
                .first()
                .and_then(|a| a.to_str())
                .ok_or_else(|| Failure::input(USAGE))?;
            let (url, ca) = parse_url_and_ca(&rest[1..])?;
            match sub {
                "dump" => Ok(Parsed::SessionDump { url, ca }),
                "watch" => Ok(Parsed::SessionWatch { url, ca }),
                _ => Err(Failure::input(USAGE)),
            }
        }
        "assistant" => {
            let sub = rest
                .first()
                .and_then(|a| a.to_str())
                .ok_or_else(|| Failure::input(USAGE))?;
            let (url, ca) = parse_url_and_ca(&rest[1..])?;
            match sub {
                "status" => Ok(Parsed::AssistantGet { url, ca }),
                "enable" => Ok(Parsed::AssistantSet {
                    enabled: true,
                    url,
                    ca,
                }),
                "disable" => Ok(Parsed::AssistantSet {
                    enabled: false,
                    url,
                    ca,
                }),
                "ensure" => Ok(Parsed::AssistantEnsure { url, ca }),
                "stop" => Ok(Parsed::AssistantStop { url, ca }),
                _ => Err(Failure::input(USAGE)),
            }
        }
        "desktop" => {
            let sub = rest
                .first()
                .and_then(|a| a.to_str())
                .ok_or_else(|| Failure::input(USAGE))?;
            if sub == "native-helper"
                && let Some(action) = rest
                    .get(1)
                    .and_then(|a| a.to_str())
                    .filter(|s| matches!(*s, "start" | "stop"))
            {
                let opts = client::option_pairs(&rest[2..], || Failure::input(USAGE))?;
                let viewer_id = opts
                    .get("--viewer-id")
                    .and_then(|v| v.to_str())
                    .map(str::to_owned)
                    .unwrap_or_else(|| Uuid::new_v4().to_string());
                let url = opts
                    .get("--url")
                    .and_then(|v| v.to_str())
                    .map(str::to_owned)
                    .unwrap_or_else(default_url_from_env);
                let ca = opts.get("--ca-file").map(|v| PathBuf::from(*v));
                return Ok(Parsed::DesktopNativeHelper {
                    action: action.to_owned(),
                    viewer_id,
                    url,
                    ca,
                });
            }
            let (url, ca) = parse_url_and_ca(&rest[1..])?;
            match sub {
                "status" | "native-helper" => Ok(Parsed::DesktopEndpointStatus { url, ca }),
                "session" => Ok(Parsed::DesktopExtra {
                    route: "api/v1/desktop/session",
                    url,
                    ca,
                }),
                "model" => Ok(Parsed::DesktopExtra {
                    route: "api/v1/desktop/model",
                    url,
                    ca,
                }),
                "identity" => Ok(Parsed::DesktopExtra {
                    route: "api/v1/desktop/identity",
                    url,
                    ca,
                }),
                "region" => Ok(Parsed::DesktopExtra {
                    route: "api/v1/desktop/region",
                    url,
                    ca,
                }),
                "mcp" => Ok(Parsed::DesktopExtra {
                    route: "api/v1/desktop/mcp",
                    url,
                    ca,
                }),
                "init" => Ok(Parsed::DesktopEndpointInit { url, ca }),
                "audio" => Ok(Parsed::DesktopExtra {
                    route: "api/v1/desktop/audio-config",
                    url,
                    ca,
                }),
                "checkpoints" => Ok(Parsed::DesktopExtra {
                    route: "api/v1/desktop/folder-checkpoints",
                    url,
                    ca,
                }),
                "monitors" => Ok(Parsed::DesktopExtra {
                    route: "api/v1/desktop/monitor-restore",
                    url,
                    ca,
                }),
                _ => Err(Failure::input(USAGE)),
            }
        }
        "worktree" => {
            let (sub, sub_rest) = rest.split_first().ok_or_else(|| Failure::input(USAGE))?;
            let sub = sub.to_str().unwrap_or("");
            if sub == "--help" || sub == "-h" {
                return Ok(Parsed::Help);
            }
            let mut url = default_url_from_env();
            let mut ca = None;
            let mut path = None;
            let mut branch = None;
            let mut base_branch = None;
            let mut force = false;
            let mut iter = sub_rest.iter();
            while let Some(arg) = iter.next() {
                match arg.to_str() {
                    Some("--url") => {
                        url = iter
                            .next()
                            .and_then(|v| v.to_str())
                            .ok_or_else(|| Failure::input(USAGE))?
                            .to_owned();
                    }
                    Some("--ca-file") => {
                        ca = Some(PathBuf::from(
                            iter.next().ok_or_else(|| Failure::input(USAGE))?,
                        ));
                    }
                    Some("--path") | Some("--repo") => {
                        path = Some(
                            iter.next()
                                .and_then(|v| v.to_str())
                                .ok_or_else(|| Failure::input(USAGE))?
                                .to_owned(),
                        );
                    }
                    Some("--branch") => {
                        branch = Some(
                            iter.next()
                                .and_then(|v| v.to_str())
                                .ok_or_else(|| Failure::input(USAGE))?
                                .to_owned(),
                        );
                    }
                    Some("--base") => {
                        base_branch = Some(
                            iter.next()
                                .and_then(|v| v.to_str())
                                .ok_or_else(|| Failure::input(USAGE))?
                                .to_owned(),
                        );
                    }
                    Some("--force") => force = true,
                    Some(v) if !v.starts_with('-') => {
                        if path.is_none() {
                            path = Some(v.to_owned());
                        } else if branch.is_none() {
                            branch = Some(v.to_owned());
                        } else {
                            return Err(Failure::input(USAGE));
                        }
                    }
                    _ => return Err(Failure::input(USAGE)),
                }
            }
            let cwd_fallback = || {
                std::env::current_dir()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|_| ".".to_owned())
            };
            match sub {
                "list" => Ok(Parsed::WorktreeList {
                    path: path.unwrap_or_else(cwd_fallback),
                    url,
                    ca,
                }),
                "create" => Ok(Parsed::WorktreeCreate {
                    repo_path: path.unwrap_or_else(cwd_fallback),
                    branch: branch.ok_or_else(|| Failure::input("missing --branch"))?,
                    base_branch,
                    url,
                    ca,
                }),
                "remove" | "rm" => Ok(Parsed::WorktreeRemove {
                    path: path.ok_or_else(|| Failure::input("missing worktree path"))?,
                    force,
                    url,
                    ca,
                }),
                _ => Err(Failure::input(USAGE)),
            }
        }
        "attach" => {
            let opts = client::option_pairs(rest, || Failure::input(USAGE))?;
            let url = opts
                .get("--url")
                .and_then(|v| v.to_str())
                .map(str::to_owned)
                .unwrap_or_else(default_url_from_env);
            let tab = match opts.get("--tab") {
                Some(v) => Some(
                    Uuid::parse_str(v.to_str().unwrap_or(""))
                        .map_err(|_| Failure::input("invalid --tab UUID"))?,
                ),
                None => None,
            };
            let pane = match opts.get("--pane") {
                Some(v) => Some(
                    Uuid::parse_str(v.to_str().unwrap_or(""))
                        .map_err(|_| Failure::input("invalid --pane UUID"))?,
                ),
                None => None,
            };
            for key in opts.keys() {
                if !matches!(*key, "--url" | "--tab" | "--pane") {
                    return Err(Failure::input(USAGE));
                }
            }
            Ok(Parsed::Attach { url, tab, pane })
        }
        _ => Err(Failure::input(USAGE)),
    }
}

fn state_workspaces(state: &Value) -> Option<&Vec<Value>> {
    state
        .get("snapshot")
        .and_then(|s| s.get("workspaces"))
        .or_else(|| state.get("workspaces"))
        .and_then(Value::as_array)
}

fn default_shell() -> String {
    std::env::var("SHELL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "/bin/bash".to_owned())
}

fn resolve_workspace_cwd_shell(state: &Value, ws_id: &str) -> (String, String) {
    if let Some(workspaces) = state_workspaces(state) {
        for ws in workspaces {
            let id = ws
                .get("id")
                .or_else(|| ws.get("workspace_id"))
                .and_then(Value::as_str);
            if id == Some(ws_id)
                && let Some(tabs) = ws.get("tabs").and_then(Value::as_array)
            {
                for tab in tabs {
                    if let Some(panes) = tab.get("panes").and_then(Value::as_array) {
                        for pane in panes {
                            if let Some(content) = pane.get("content")
                                && let Some(cwd) = content.get("cwd").and_then(Value::as_str)
                            {
                                let shell = content
                                    .get("shell")
                                    .and_then(Value::as_str)
                                    .map(str::to_owned)
                                    .unwrap_or_else(default_shell);
                                return (cwd.to_owned(), shell);
                            }
                        }
                    }
                }
            }
        }
    }
    let cwd = std::env::current_dir()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "/".to_owned());
    (cwd, default_shell())
}

fn resolve_pane_cwd_shell_tab(state: &Value, pane_id: &str) -> (String, String, String) {
    if let Some(workspaces) = state_workspaces(state) {
        for ws in workspaces {
            if let Some(tabs) = ws.get("tabs").and_then(Value::as_array) {
                for tab in tabs {
                    let tab_id = tab
                        .get("id")
                        .or_else(|| tab.get("tab_id"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    if let Some(panes) = tab.get("panes").and_then(Value::as_array) {
                        for pane in panes {
                            let pid = pane
                                .get("id")
                                .or_else(|| pane.get("pane_id"))
                                .and_then(Value::as_str);
                            if pid == Some(pane_id) {
                                let content = pane.get("content");
                                let cwd = content
                                    .and_then(|c| c.get("cwd").and_then(Value::as_str))
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| {
                                        std::env::current_dir()
                                            .map(|p| p.to_string_lossy().into_owned())
                                            .unwrap_or_else(|_| "/".to_owned())
                                    });
                                let shell = content
                                    .and_then(|c| c.get("shell").and_then(Value::as_str))
                                    .map(str::to_owned)
                                    .unwrap_or_else(default_shell);
                                return (cwd, shell, tab_id);
                            }
                        }
                    }
                }
            }
        }
    }
    let cwd = std::env::current_dir()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "/".to_owned());
    (cwd, default_shell(), String::new())
}

fn summarize_tabs(state: &Value) -> Value {
    let mut rows = Vec::new();
    if let Some(workspaces) = state_workspaces(state) {
        for ws in workspaces {
            let ws_id = ws.get("workspace_id").or_else(|| ws.get("id")).cloned();
            let ws_label = ws.get("label").cloned();
            if let Some(tabs) = ws.get("tabs").and_then(Value::as_array) {
                for tab in tabs {
                    let tid = tab.get("tab_id").or_else(|| tab.get("id")).cloned();
                    let pane_count = tab
                        .get("panes")
                        .and_then(Value::as_array)
                        .map(|a| a.len())
                        .unwrap_or(0);
                    rows.push(json!({
                        "id": tid,
                        "workspaceId": ws_id,
                        "workspace_id": ws_id,
                        "workspace_label": ws_label,
                        "tab_id": tid,
                        "label": tab.get("label"),
                        "pane_count": pane_count,
                    }));
                }
            }
        }
    }
    json!({ "tabs": rows })
}

fn summarize_panes(state: &Value) -> Value {
    let mut rows = Vec::new();
    if let Some(workspaces) = state_workspaces(state) {
        for ws in workspaces {
            let ws_id = ws.get("workspace_id").or_else(|| ws.get("id")).cloned();
            if let Some(tabs) = ws.get("tabs").and_then(Value::as_array) {
                for tab in tabs {
                    let tab_id = tab.get("tab_id").or_else(|| tab.get("id")).cloned();
                    if let Some(panes) = tab.get("panes").and_then(Value::as_array) {
                        for pane in panes {
                            let pid = pane.get("pane_id").or_else(|| pane.get("id")).cloned();
                            rows.push(json!({
                                "id": pid,
                                "workspaceId": ws_id,
                                "tabId": tab_id,
                                "workspace_id": ws_id,
                                "tab_id": tab_id,
                                "pane_id": pid,
                                "label": pane.get("label"),
                                "kind": pane.get("kind").or_else(|| pane.get("content").and_then(|c| c.get("kind"))),
                                "cwd": pane.get("content").and_then(|c| c.get("cwd")),
                            }));
                        }
                    }
                }
            }
        }
    }
    json!({ "panes": rows })
}

async fn api_request(
    raw_url: &str,
    ca: Option<&Path>,
    method: reqwest::Method,
    route: &str,
    body: Option<Value>,
) -> Result<Value, Failure> {
    let (base, ca) = client::server(raw_url, ca)?;
    let http = client::http(ca.clone()).await?;
    let target = base.join(route).map_err(|_| client::network())?;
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
    let send_once = |sess: &str| {
        let mut req = http
            .request(method.clone(), target.clone())
            .header(header::COOKIE, format!("soda_rust_session={sess}"));
        if let Some(payload) = body.clone() {
            req = req.json(&payload);
        }
        req.send()
    };
    let resp = send_once(&session).await.map_err(|_| client::network())?;
    let resp = if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
        if let Some(store) = client::SessionStore::default_store() {
            store.clear(base.as_str());
        }
        if let Ok(token) = client::secret("SODA_TOKEN") {
            let fresh = client::login_and_cache(&base, ca, &token).await?;
            send_once(&fresh).await.map_err(|_| client::network())?
        } else {
            resp
        }
    } else {
        resp
    };
    let bytes = client::bounded_body(resp, 4 * 1024 * 1024).await?;
    serde_json::from_slice(&bytes).map_err(|_| client::network())
}

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let parsed = parse(args)?;
    let mut stdout = io::stdout().lock();
    if matches!(parsed, Parsed::Help) {
        writeln!(stdout, "{USAGE}").map_err(Failure::io)?;
        return stdout.flush().map_err(Failure::io);
    }
    if let Parsed::Attach { url, tab, pane } = parsed {
        let exe = std::env::current_exe().map_err(Failure::io)?;
        let tui_bin = exe
            .parent()
            .map(|p| p.join("soda-tui"))
            .filter(|p| p.is_file())
            .unwrap_or_else(|| PathBuf::from("soda-tui"));
        let mut cmd = Command::new(tui_bin);
        cmd.args(["--url", &url]);
        if let Some(t) = tab {
            cmd.args(["--tab", &t.to_string()]);
        }
        if let Some(p) = pane {
            cmd.args(["--pane", &p.to_string()]);
        }
        let status = cmd
            .status()
            .map_err(|e| Failure::input(format!("failed to launch soda-tui: {e}")))?;
        if !status.success() {
            return Err(Failure {
                name: "AttachError",
                message: format!("soda-tui exited with status {status}"),
                code: status.code().unwrap_or(1) as u8,
            });
        }
        return Ok(());
    }

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(Failure::io)?;
    let output = rt.block_on(async {
        match parsed {
            Parsed::TabList { url, ca } => {
                let state = api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::GET,
                    "api/v1/state",
                    None,
                )
                .await?;
                Ok(summarize_tabs(&state))
            }
            Parsed::TabCreate {
                workspace,
                label,
                url,
                ca,
            } => {
                let state = api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::GET,
                    "api/v1/state",
                    None,
                )
                .await
                .unwrap_or(Value::Null);
                let (cwd, shell) = resolve_workspace_cwd_shell(&state, &workspace.to_string());
                let mut res = api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    "api/v1/state/edit",
                    Some(json!({
                        "op": "add_tab",
                        "workspace_id": workspace.to_string(),
                        "cwd": cwd,
                        "shell": shell,
                    })),
                )
                .await?;
                if let (Some(label), Some(tab_id)) = (
                    label,
                    res.get("tab_id").and_then(Value::as_str).map(str::to_owned),
                ) {
                    api_request(
                        &url,
                        ca.as_deref(),
                        reqwest::Method::POST,
                        "api/v1/state/edit",
                        Some(json!({ "op": "rename_tab", "tab_id": tab_id, "label": label })),
                    )
                    .await?;
                }
                if let Some(obj) = res.as_object_mut() {
                    let tid = obj
                        .get("tab_id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let pid = obj
                        .get("pane_id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    obj.insert(
                        "tab".into(),
                        json!({ "id": tid, "workspaceId": workspace.to_string() }),
                    );
                    obj.insert(
                        "pane".into(),
                        json!({ "id": pid, "tabId": tid, "virtual": false }),
                    );
                }
                Ok(res)
            }
            Parsed::TabClose { tab, url, ca } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    "api/v1/state/edit",
                    Some(json!({
                        "op": "close_tab",
                        "tab_id": tab.to_string(),
                        "expected_pane_ids": null,
                    })),
                )
                .await
            }
            Parsed::TabRename {
                tab,
                label,
                url,
                ca,
            } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    "api/v1/state/edit",
                    Some(json!({ "op": "rename_tab", "tab_id": tab.to_string(), "label": label })),
                )
                .await
            }
            Parsed::PaneList { url, ca } => {
                let state = api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::GET,
                    "api/v1/state",
                    None,
                )
                .await?;
                Ok(summarize_panes(&state))
            }
            Parsed::PaneCurrent { url, ca } => {
                let state = api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::GET,
                    "api/v1/state",
                    None,
                )
                .await?;
                let focus = state
                    .get("snapshot")
                    .and_then(|s| s.get("focus"))
                    .or_else(|| state.get("focus"))
                    .cloned()
                    .unwrap_or(Value::Null);
                Ok(json!({ "focus": focus }))
            }
            Parsed::PaneStatus { pane, url, ca } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::GET,
                    &format!("api/v1/panes/{pane}/status"),
                    None,
                )
                .await
            }
            Parsed::PaneStart { pane, url, ca } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    &format!("api/v1/panes/{pane}/start"),
                    None,
                )
                .await
            }
            Parsed::PaneClose { pane, url, ca } => {
                if let Ok(self_id) = std::env::var("SODA_PANE_ID")
                    && self_id.trim().eq_ignore_ascii_case(&pane.to_string())
                    && std::env::var("SODA_ALLOW_SELF_CLOSE").ok().as_deref() != Some("1")
                {
                    return Err(Failure::input(
                        "refusing to close the current pane (SODA_PANE_ID); set SODA_ALLOW_SELF_CLOSE=1 to override",
                    ));
                }
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    "api/v1/state/edit",
                    Some(json!({ "op": "close_pane", "pane_id": pane.to_string() })),
                )
                .await
            }
            Parsed::MachineExtra {
                method,
                path,
                body,
                out_file,
                url,
                ca,
            } => {
                let m = if method == "POST" {
                    reqwest::Method::POST
                } else {
                    reqwest::Method::GET
                };
                let val = api_request(&url, ca.as_deref(), m, &path, body).await?;
                if let Some(out) = out_file {
                    let serialized = serde_json::to_string_pretty(&val).map_err(|_| client::network())?;
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
                        let mut f = std::fs::OpenOptions::new()
                            .create(true)
                            .write(true)
                            .truncate(true)
                            .mode(0o600)
                            .open(&out)
                            .map_err(Failure::io)?;
                        f.write_all(serialized.as_bytes()).map_err(Failure::io)?;
                        let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o600));
                    }
                    #[cfg(not(unix))]
                    {
                        std::fs::write(&out, serialized.as_bytes()).map_err(Failure::io)?;
                    }
                }
                Ok(val)
            }
            Parsed::WorkExtra {
                method,
                path,
                body,
                url,
                ca,
            } => {
                let m = if method == "POST" {
                    reqwest::Method::POST
                } else {
                    reqwest::Method::GET
                };
                api_request(&url, ca.as_deref(), m, &path, body).await
            }
            Parsed::PaneRead {
                pane,
                raw,
                follow,
                lines,
                url,
                ca,
            } => {
                if follow {
                    let mut last_screen = String::new();
                    loop {
                        if let Ok(val) = api_request(
                            &url,
                            ca.as_deref(),
                            reqwest::Method::GET,
                            &format!("api/v1/panes/{pane}"),
                            None,
                        )
                        .await
                            && let Some(arr) = val
                                .get("terminal")
                                .and_then(|t| t.get("screen"))
                                .and_then(Value::as_array)
                        {
                            let mut screen_lines: Vec<String> = arr
                                .iter()
                                .filter_map(Value::as_str)
                                .map(|line| if raw { line.to_owned() } else { strip_ansi(line) })
                                .collect();
                            if let Some(n) = lines {
                                let keep = screen_lines.len().saturating_sub(n);
                                screen_lines.drain(0..keep);
                            }
                            let joined = screen_lines.join("\n");
                            if joined != last_screen {
                                if raw {
                                    let _ = writeln!(io::stdout().lock(), "{joined}");
                                } else {
                                    let _ = writeln!(
                                        io::stdout().lock(),
                                        "{}",
                                        json!({ "pane_id": pane.to_string(), "screen": screen_lines })
                                    );
                                }
                                let _ = io::stdout().flush();
                                last_screen = joined;
                            }
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                    }
                }
                let mut val = match api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::GET,
                    &format!("api/v1/panes/{pane}"),
                    None,
                )
                .await
                {
                    Ok(val) => val,
                    Err(_) => {
                        api_request(
                            &url,
                            ca.as_deref(),
                            reqwest::Method::GET,
                            &format!("api/v1/panes/{pane}/history"),
                            None,
                        )
                        .await?
                    }
                };
                if let Some(arr) = val
                    .get_mut("terminal")
                    .and_then(|t| t.get_mut("screen"))
                    .and_then(Value::as_array_mut)
                {
                    if let Some(n) = lines {
                        let keep = arr.len().saturating_sub(n);
                        arr.drain(0..keep);
                    }
                    if !raw {
                        for item in arr.iter_mut() {
                            if let Some(s) = item.as_str() {
                                *item = Value::String(strip_ansi(s));
                            }
                        }
                    }
                }
                if raw
                    && let Some(arr) = val
                        .get("terminal")
                        .and_then(|t| t.get("screen"))
                        .and_then(Value::as_array)
                {
                    let text: String = arr
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join("\n");
                    return Ok(json!({ "raw": text }));
                }
                Ok(val)
            }
            Parsed::PaneObserve { pane, url, ca } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::GET,
                    &format!("api/v1/panes/{pane}"),
                    None,
                )
                .await
            }
            Parsed::PaneReportMetadata {
                pane,
                payload,
                source,
                ttl_seconds,
                clear,
                clear_token,
                url,
                ca,
            } => {
                let body = build_report_metadata_body(
                    "paneId",
                    pane,
                    payload.as_deref(),
                    source.as_deref(),
                    ttl_seconds,
                    clear,
                    clear_token.as_deref(),
                );
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    "api/v1/metadata/report",
                    Some(body),
                )
                .await
            }
            Parsed::WorkspaceReportMetadata {
                workspace,
                payload,
                source,
                ttl_seconds,
                clear,
                clear_token,
                url,
                ca,
            } => {
                let body = build_report_metadata_body(
                    "workspaceId",
                    workspace,
                    payload.as_deref(),
                    source.as_deref(),
                    ttl_seconds,
                    clear,
                    clear_token.as_deref(),
                );
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    "api/v1/metadata/report",
                    Some(body),
                )
                .await
            }
            Parsed::PaneSplit {
                pane,
                direction,
                url,
                ca,
            } => {
                let state = api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::GET,
                    "api/v1/state",
                    None,
                )
                .await
                .unwrap_or(Value::Null);
                let (cwd, shell, tab_id) = resolve_pane_cwd_shell_tab(&state, &pane.to_string());
                let dir = match direction.as_str() {
                    "horizontal" | "right" | "left" => "right",
                    "vertical" | "down" | "bottom" | "up" => "down",
                    other => other,
                };
                let mut res = api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    "api/v1/state/edit",
                    Some(json!({
                        "op": "split_pane",
                        "pane_id": pane.to_string(),
                        "direction": dir,
                        "ratio": 0.5,
                        "cwd": cwd,
                        "shell": shell,
                    })),
                )
                .await?;
                if let Some(obj) = res.as_object_mut() {
                    let pid = obj
                        .get("pane_id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    obj.insert(
                        "pane".into(),
                        json!({ "id": pid, "tabId": tab_id, "virtual": false }),
                    );
                }
                Ok(res)
            }
            Parsed::PaneSend {
                pane,
                text,
                append_cr,
                url,
                ca,
            } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    &format!("api/v1/panes/{pane}/input-raw"),
                    Some(json!({ "data": text, "appendCr": append_cr })),
                )
                .await
            }
            Parsed::SessionDump { url, ca } => {
                let mut state = api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::GET,
                    "api/v1/state",
                    None,
                )
                .await?;
                let tabs = summarize_tabs(&state)
                    .get("tabs")
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                let panes = summarize_panes(&state)
                    .get("panes")
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                if let Some(obj) = state.as_object_mut() {
                    obj.entry("tabs").or_insert(tabs);
                    obj.entry("panes").or_insert(panes);
                }
                Ok(state)
            }
            Parsed::SessionWatch { url, ca } => {
                let mut last_raw = String::new();
                loop {
                    let state = api_request(
                        &url,
                        ca.as_deref(),
                        reqwest::Method::GET,
                        "api/v1/state",
                        None,
                    )
                    .await?;
                    let serialized = serde_json::to_string(&state).unwrap_or_default();
                    if serialized != last_raw {
                        println!("{serialized}");
                        last_raw = serialized;
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
            }
            Parsed::NotificationList { url, ca } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::GET,
                    "api/v1/extension-notices",
                    None,
                )
                .await
            }
            Parsed::NotificationTest { url, ca } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    "api/v1/notifications/test",
                    Some(json!({})),
                )
                .await
            }
            Parsed::AssistantEnsure { url, ca } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    "api/v1/assistant/ensure",
                    Some(json!({})),
                )
                .await
            }
            Parsed::AssistantStop { url, ca } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    "api/v1/assistant/stop",
                    None,
                )
                .await
            }
            Parsed::DesktopExtra { route, url, ca } => {
                api_request(&url, ca.as_deref(), reqwest::Method::GET, route, None).await
            }
            Parsed::AssistantGet { url, ca } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::GET,
                    "api/v1/assistant/settings",
                    None,
                )
                .await
            }
            Parsed::AssistantSet { enabled, url, ca } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    "api/v1/assistant/settings",
                    Some(json!({ "enabled": enabled })),
                )
                .await
            }
            Parsed::DesktopEndpointStatus { url, ca } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::GET,
                    "api/v1/desktop/endpoint/status",
                    None,
                )
                .await
            }
            Parsed::DesktopEndpointInit { url, ca } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    "api/v1/desktop/endpoint/initialize",
                    Some(json!({})),
                )
                .await
            }
            Parsed::DesktopNativeHelper {
                action,
                viewer_id,
                url,
                ca,
            } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    &format!("api/v1/desktop/native-helper/{action}"),
                    Some(json!({ "viewerId": viewer_id })),
                )
                .await
            }
            Parsed::WorktreeList { path, url, ca } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    "api/v1/worktrees/list",
                    Some(json!({ "repoPath": path })),
                )
                .await
            }
            Parsed::WorktreeCreate {
                repo_path,
                branch,
                base_branch,
                url,
                ca,
            } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    "api/v1/worktrees/create",
                    Some(json!({
                        "repoPath": repo_path,
                        "branch": branch,
                        "baseBranch": base_branch,
                    })),
                )
                .await
            }
            Parsed::WorktreeRemove {
                path,
                force,
                url,
                ca,
            } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    "api/v1/worktrees/remove",
                    Some(json!({ "path": path, "force": force })),
                )
                .await
            }
            Parsed::Help | Parsed::Attach { .. } => unreachable!(),
        }
    })?;
    writeln!(stdout, "{output}").map_err(Failure::io)?;
    stdout.flush().map_err(Failure::io)
}

/// Strip ANSI CSI, OSC, and 2-byte ESC sequences from terminal text when `--raw` is omitted.
pub(crate) fn strip_ansi(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == 0x1b {
            if i + 1 < bytes.len() {
                match bytes[i + 1] {
                    b'[' => {
                        // CSI sequence: ESC [ ... final byte 0x40..=0x7E
                        i += 2;
                        while i < bytes.len() && !(0x40..=0x7e).contains(&bytes[i]) {
                            i += 1;
                        }
                        if i < bytes.len() {
                            i += 1;
                        }
                        continue;
                    }
                    b']' | b'P' | b'_' | b'^' => {
                        // OSC / DCS / APC / PM: terminated by BEL (0x07) or ST (ESC \)
                        i += 2;
                        while i < bytes.len() {
                            if bytes[i] == 0x07 {
                                i += 1;
                                break;
                            }
                            if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                                i += 2;
                                break;
                            }
                            i += 1;
                        }
                        continue;
                    }
                    b if b.is_ascii() => {
                        i += 2;
                        continue;
                    }
                    _ => {
                        // Standalone ESC followed by non-ASCII UTF-8: drop only ESC, keep char boundary intact.
                        i += 1;
                        continue;
                    }
                }
            } else {
                break;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn parses_tab_pane_assistant_and_attach() {
        assert_eq!(
            parse(&os(&["tab", "list", "--url", "http://127.0.0.1:7780"])).unwrap(),
            Parsed::TabList {
                url: "http://127.0.0.1:7780".into(),
                ca: None,
            }
        );
        let id = Uuid::new_v4();
        assert_eq!(
            parse(&os(&[
                "pane",
                "status",
                &id.to_string(),
                "--url",
                "http://127.0.0.1:7780"
            ]))
            .unwrap(),
            Parsed::PaneStatus {
                pane: id,
                url: "http://127.0.0.1:7780".into(),
                ca: None,
            }
        );
        assert_eq!(
            parse(&os(&[
                "assistant",
                "enable",
                "--url",
                "http://127.0.0.1:7780"
            ]))
            .unwrap(),
            Parsed::AssistantSet {
                enabled: true,
                url: "http://127.0.0.1:7780".into(),
                ca: None,
            }
        );
    }

    #[test]
    fn summarizes_tabs_and_panes_from_state_json() {
        let state = json!({
            "workspaces": [{
                "workspace_id": "w1",
                "label": "main",
                "tabs": [{
                    "tab_id": "t1",
                    "label": "tab1",
                    "panes": [
                        { "pane_id": "p1", "label": "sh", "kind": "terminal" },
                        { "pane_id": "p2", "label": "app", "kind": "app" }
                    ]
                }]
            }]
        });
        assert_eq!(summarize_tabs(&state)["tabs"][0]["pane_count"], 2);
        assert_eq!(
            summarize_panes(&state)["panes"].as_array().unwrap().len(),
            2
        );
    }

    #[test]
    fn parses_report_metadata_for_pane_and_workspace() {
        let id = Uuid::new_v4();
        let parsed = parse(&os(&[
            "pane",
            "report-metadata",
            &id.to_string(),
            "{\"branch\":\"main\"}",
            "--source",
            "git",
            "--ttl",
            "60",
            "--clear-token",
            "tok",
            "--url",
            "http://127.0.0.1:7780",
        ]))
        .unwrap();
        assert_eq!(
            parsed,
            Parsed::PaneReportMetadata {
                pane: id,
                payload: Some("{\"branch\":\"main\"}".into()),
                source: Some("git".into()),
                ttl_seconds: Some(60),
                clear: false,
                clear_token: Some("tok".into()),
                url: "http://127.0.0.1:7780".into(),
                ca: None,
            }
        );
        let ws = Uuid::new_v4();
        let cleared = parse(&os(&[
            "workspace",
            "report-metadata",
            &ws.to_string(),
            "--source",
            "ci",
            "--clear",
            "--clear-token",
            "secret",
        ]))
        .unwrap();
        assert_eq!(
            cleared,
            Parsed::WorkspaceReportMetadata {
                workspace: ws,
                payload: None,
                source: Some("ci".into()),
                ttl_seconds: None,
                clear: true,
                clear_token: Some("secret".into()),
                url: default_url_from_env(),
                ca: None,
            }
        );
        // Verify --url before --clear does not swallow the URL value as payload
        let url_first = parse(&os(&[
            "pane",
            "report-metadata",
            &id.to_string(),
            "--url",
            "http://127.0.0.1:9999",
            "--clear",
        ]))
        .unwrap();
        assert_eq!(
            url_first,
            Parsed::PaneReportMetadata {
                pane: id,
                payload: None,
                source: None,
                ttl_seconds: None,
                clear: true,
                clear_token: None,
                url: "http://127.0.0.1:9999".into(),
                ca: None,
            }
        );
        assert_eq!(
            strip_ansi("\x1b[32mhello\x1b[0m \x1b]0;title\x07world\x1bあ"),
            "hello worldあ"
        );
    }
}
