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
  sodactl tab list --url URL [--ca-file ABS]
  sodactl pane list --url URL [--ca-file ABS]
  sodactl pane status|start PANE_UUID --url URL [--ca-file ABS]
  sodactl pane send PANE_UUID TEXT --url URL [--ca-file ABS]
  sodactl session dump|watch --url URL [--ca-file ABS]
  sodactl assistant status|enable|disable --url URL [--ca-file ABS]
  sodactl desktop status|init --url URL [--ca-file ABS]
  sodactl attach [--tab UUID | --pane UUID] --url URL
  sodactl exec ...   (alias for `sodactl work exec ...`)";

pub(super) fn matches(args: &[OsString]) -> bool {
    args.first().and_then(|a| a.to_str()).is_some_and(|s| {
        matches!(
            s,
            "tab" | "pane" | "session" | "assistant" | "desktop" | "attach"
        )
    })
}

#[derive(Debug, PartialEq, Eq)]
enum Parsed {
    Help,
    TabList {
        url: String,
        ca: Option<PathBuf>,
    },
    PaneList {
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
    PaneSend {
        pane: Uuid,
        text: String,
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
    AssistantGet {
        url: String,
        ca: Option<PathBuf>,
    },
    AssistantSet {
        enabled: bool,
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
    Attach {
        url: String,
        tab: Option<Uuid>,
        pane: Option<Uuid>,
    },
}

fn parse_url_and_ca(rest: &[OsString]) -> Result<(String, Option<PathBuf>), Failure> {
    let opts = client::option_pairs(rest, || Failure::input(USAGE))?;
    let url = opts
        .get("--url")
        .and_then(|v| v.to_str())
        .ok_or_else(|| Failure::input("--url is required"))?
        .to_owned();
    let ca = opts.get("--ca-file").map(|v| PathBuf::from(*v));
    for key in opts.keys() {
        if !matches!(*key, "--url" | "--ca-file") {
            return Err(Failure::input(USAGE));
        }
    }
    Ok((url, ca))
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
        "tab" => {
            let sub = rest
                .first()
                .and_then(|a| a.to_str())
                .ok_or_else(|| Failure::input(USAGE))?;
            if sub != "list" {
                return Err(Failure::input(USAGE));
            }
            let (url, ca) = parse_url_and_ca(&rest[1..])?;
            Ok(Parsed::TabList { url, ca })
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
                "status" | "start" => {
                    let raw_id = rest
                        .get(1)
                        .and_then(|a| a.to_str())
                        .ok_or_else(|| Failure::input("PANE_UUID is required"))?;
                    let pane =
                        Uuid::parse_str(raw_id).map_err(|_| Failure::input("invalid PANE_UUID"))?;
                    let (url, ca) = parse_url_and_ca(&rest[2..])?;
                    if sub == "start" {
                        Ok(Parsed::PaneStart { pane, url, ca })
                    } else {
                        Ok(Parsed::PaneStatus { pane, url, ca })
                    }
                }
                "send" => {
                    let raw_id = rest
                        .get(1)
                        .and_then(|a| a.to_str())
                        .ok_or_else(|| Failure::input("PANE_UUID is required"))?;
                    let pane =
                        Uuid::parse_str(raw_id).map_err(|_| Failure::input("invalid PANE_UUID"))?;
                    let text = rest
                        .get(2)
                        .and_then(|a| a.to_str())
                        .ok_or_else(|| Failure::input("TEXT is required"))?
                        .to_owned();
                    let (url, ca) = parse_url_and_ca(&rest[3..])?;
                    Ok(Parsed::PaneSend {
                        pane,
                        text,
                        url,
                        ca,
                    })
                }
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
                _ => Err(Failure::input(USAGE)),
            }
        }
        "desktop" => {
            let sub = rest
                .first()
                .and_then(|a| a.to_str())
                .ok_or_else(|| Failure::input(USAGE))?;
            let (url, ca) = parse_url_and_ca(&rest[1..])?;
            match sub {
                "status" => Ok(Parsed::DesktopEndpointStatus { url, ca }),
                "init" => Ok(Parsed::DesktopEndpointInit { url, ca }),
                _ => Err(Failure::input(USAGE)),
            }
        }
        "attach" => {
            let opts = client::option_pairs(rest, || Failure::input(USAGE))?;
            let url = opts
                .get("--url")
                .and_then(|v| v.to_str())
                .ok_or_else(|| Failure::input("--url is required"))?
                .to_owned();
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

fn summarize_tabs(state: &Value) -> Value {
    let mut rows = Vec::new();
    if let Some(workspaces) = state.get("workspaces").and_then(Value::as_array) {
        for ws in workspaces {
            let ws_id = ws.get("workspace_id").or_else(|| ws.get("id")).cloned();
            let ws_label = ws.get("label").cloned();
            if let Some(tabs) = ws.get("tabs").and_then(Value::as_array) {
                for tab in tabs {
                    let pane_count = tab
                        .get("panes")
                        .and_then(Value::as_array)
                        .map(|a| a.len())
                        .unwrap_or(0);
                    rows.push(json!({
                        "workspace_id": ws_id,
                        "workspace_label": ws_label,
                        "tab_id": tab.get("tab_id").or_else(|| tab.get("id")),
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
    if let Some(workspaces) = state.get("workspaces").and_then(Value::as_array) {
        for ws in workspaces {
            let ws_id = ws.get("workspace_id").or_else(|| ws.get("id")).cloned();
            if let Some(tabs) = ws.get("tabs").and_then(Value::as_array) {
                for tab in tabs {
                    let tab_id = tab.get("tab_id").or_else(|| tab.get("id")).cloned();
                    if let Some(panes) = tab.get("panes").and_then(Value::as_array) {
                        for pane in panes {
                            rows.push(json!({
                                "workspace_id": ws_id,
                                "tab_id": tab_id,
                                "pane_id": pane.get("pane_id").or_else(|| pane.get("id")),
                                "label": pane.get("label"),
                                "kind": pane.get("kind"),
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
    let session = client::secret("SODA_SESSION")?;
    let http = client::http(ca).await?;
    let target = base.join(route).map_err(|_| client::network())?;
    let mut req = http
        .request(method, target)
        .header(header::COOKIE, format!("soda_session={session}"));
    if let Some(payload) = body {
        req = req.json(&payload);
    }
    let resp = req.send().await.map_err(|_| client::network())?;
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
            Parsed::PaneSend {
                pane,
                text,
                url,
                ca,
            } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::POST,
                    "api/v1/assistant/chat",
                    Some(json!({ "paneId": pane.to_string(), "text": text })),
                )
                .await
            }
            Parsed::SessionDump { url, ca } => {
                api_request(
                    &url,
                    ca.as_deref(),
                    reqwest::Method::GET,
                    "api/v1/state",
                    None,
                )
                .await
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
            Parsed::Help | Parsed::Attach { .. } => unreachable!(),
        }
    })?;
    writeln!(stdout, "{output}").map_err(Failure::io)?;
    stdout.flush().map_err(Failure::io)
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
}
