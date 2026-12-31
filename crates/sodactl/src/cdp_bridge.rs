//! Native Rust VS Code CDP bridge (`sodactl cdp-bridge`), replacing Node `cdp-bridge.mjs`.
//! Connects local loopback Chrome DevTools Protocol (VS Code workbench) to Sodashitsu
//! `/desktop-cdp?role=bridge` with full one-shot and `--remember` resident-device support.

use crate::{Failure, client};
use futures_util::{SinkExt, StreamExt};
use reqwest::{StatusCode, Url, header};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tokio::sync::mpsc;
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        Message,
        handshake::client::generate_key,
        protocol::{Role, WebSocketConfig},
    },
};
use uuid::Uuid;

const USAGE: &str = "\
Usage:
  sodactl cdp-bridge --cdp http://127.0.0.1:9222 --list
  sodactl cdp-bridge --soda URL --token TOKEN [--target ID] [--cdp http://127.0.0.1:9222] [--allow-input] [--allow-fit] [--remember] [--profile PATH] [--ca-file ABS]
  sodactl cdp-bridge [--profile PATH] [--ca-file ABS]   (reconnect with saved --remember profile)";

const MAX_FRAME_BYTES: usize = 3 * 1024 * 1024;
const WS_MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BridgeProfile {
    version: u32,
    origin: String,
    endpoint: String,
    device_id: String,
    secret: String,
    target_id: String,
    allow_input: bool,
    allow_fit: bool,
}

#[derive(Clone, Debug)]
struct CdpTarget {
    id: String,
    title: String,
    url: String,
    ws_url: String,
}

#[derive(Debug)]
struct Options {
    soda: Option<String>,
    token: Option<String>,
    target: Option<String>,
    cdp: Option<String>,
    profile_path: PathBuf,
    ca_file: Option<PathBuf>,
    list: bool,
    allow_input: bool,
    allow_fit: bool,
    remember: bool,
}

pub(super) fn matches(args: &[OsString]) -> bool {
    args.first()
        .and_then(|a| a.to_str())
        .is_some_and(|cmd| cmd == "cdp-bridge")
}

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let opts = parse_args(&args[1..])?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| client::network())?;
    rt.block_on(execute(opts))
}

fn default_profile_path() -> PathBuf {
    #[cfg(windows)]
    {
        let base = std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("USERPROFILE")
                    .map(|h| PathBuf::from(h).join("AppData").join("Local"))
            })
            .unwrap_or_else(std::env::temp_dir);
        base.join("Sodashitsu").join("vscode-cdp").join("bridge.json")
    }
    #[cfg(not(windows))]
    {
        let base = std::env::var_os("XDG_STATE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(|h| PathBuf::from(h).join(".local").join("state"))
            })
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        base.join("sodashitsu").join("vscode-cdp").join("bridge.json")
    }
}

fn parse_args(args: &[OsString]) -> Result<Options, Failure> {
    let mut soda = None;
    let mut token = None;
    let mut target = None;
    let mut cdp = None;
    let mut profile_path = None;
    let mut ca_file = None;
    let mut list = false;
    let mut allow_input = false;
    let mut allow_fit = false;
    let mut remember = false;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].to_str() {
            Some("--help" | "-h") => return Err(Failure::input(USAGE)),
            Some("--list") => {
                list = true;
                i += 1;
            }
            Some("--allow-input") => {
                allow_input = true;
                i += 1;
            }
            Some("--allow-fit") => {
                allow_fit = true;
                i += 1;
            }
            Some("--remember") => {
                remember = true;
                i += 1;
            }
            Some("--soda") => {
                let v = args
                    .get(i + 1)
                    .and_then(|s| s.to_str())
                    .ok_or_else(|| Failure::input(USAGE))?;
                soda = Some(v.to_owned());
                i += 2;
            }
            Some("--token") => {
                let v = args
                    .get(i + 1)
                    .and_then(|s| s.to_str())
                    .ok_or_else(|| Failure::input(USAGE))?;
                token = Some(v.to_owned());
                i += 2;
            }
            Some("--target") => {
                let v = args
                    .get(i + 1)
                    .and_then(|s| s.to_str())
                    .ok_or_else(|| Failure::input(USAGE))?;
                target = Some(v.to_owned());
                i += 2;
            }
            Some("--cdp") => {
                let v = args
                    .get(i + 1)
                    .and_then(|s| s.to_str())
                    .ok_or_else(|| Failure::input(USAGE))?;
                cdp = Some(v.to_owned());
                i += 2;
            }
            Some("--profile") => {
                let v = args.get(i + 1).ok_or_else(|| Failure::input(USAGE))?;
                profile_path = Some(PathBuf::from(v));
                i += 2;
            }
            Some("--ca-file") => {
                let v = args.get(i + 1).ok_or_else(|| Failure::input(USAGE))?;
                ca_file = Some(PathBuf::from(v));
                i += 2;
            }
            _ => return Err(Failure::input(USAGE)),
        }
    }
    if allow_fit && !allow_input {
        return Err(Failure::input("--allow-fit には --allow-input が必要です"));
    }
    Ok(Options {
        soda,
        token,
        target,
        cdp,
        profile_path: profile_path.unwrap_or_else(default_profile_path),
        ca_file,
        list,
        allow_input,
        allow_fit,
        remember,
    })
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_loopback_host(url: &Url) -> bool {
    matches!(
        url.host(),
        Some(url::Host::Ipv4(ip)) if ip.is_loopback()
    ) || matches!(
        url.host(),
        Some(url::Host::Ipv6(ip)) if ip.is_loopback()
    ) || matches!(
        url.host_str(),
        Some("localhost")
    )
}

fn validate_loopback_url(raw: &str, websocket: bool) -> Result<Url, Failure> {
    let url = Url::parse(raw)
        .map_err(|_| Failure::input("CDPにはHTTP loopback URLを指定してください"))?;
    let expected_scheme = if websocket { "ws" } else { "http" };
    if url.scheme() != expected_scheme
        || !is_loopback_host(&url)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.query().is_some()
        || (!websocket && url.path() != "/")
    {
        return Err(Failure::input(
            "CDPにはHTTP loopback URLを指定してください",
        ));
    }
    Ok(url)
}

fn validate_soda_origin(raw: &str) -> Result<Url, Failure> {
    let url = Url::parse(raw).map_err(|_| {
        Failure::input("SodashitsuにはHTTPSのorigin（ローカル確認はHTTP loopback）を指定してください")
    })?;
    let allowed = url.scheme() == "https" || (url.scheme() == "http" && is_loopback_host(&url));
    if !allowed
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
    {
        return Err(Failure::input(
            "SodashitsuにはHTTPSのorigin（ローカル確認はHTTP loopback）を指定してください",
        ));
    }
    Ok(url)
}

fn validate_profile(profile: BridgeProfile) -> Result<BridgeProfile, Failure> {
    if profile.version != 1
        || Uuid::parse_str(&profile.device_id).is_err()
        || !is_hex64(&profile.secret)
        || profile.target_id.is_empty()
        || profile.target_id.len() > 256
        || (profile.allow_fit && !profile.allow_input)
    {
        return Err(Failure::input("保存したブリッジ設定が不正です"));
    }
    let origin = validate_soda_origin(&profile.origin)?;
    let endpoint = validate_loopback_url(&profile.endpoint, false)?;
    Ok(BridgeProfile {
        origin: origin.origin().ascii_serialization(),
        endpoint: endpoint.as_str().to_owned(),
        ..profile
    })
}

fn read_profile(path: &Path) -> Result<Option<BridgeProfile>, Failure> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Failure::io(e)),
    };
    if bytes.len() > 16384 {
        return Err(Failure::input("保存したブリッジ設定が大きすぎます"));
    }
    let parsed: BridgeProfile = serde_json::from_slice(&bytes).map_err(|_| {
        Failure::input("保存したブリッジ設定が不正です。登録を解除して作り直してください")
    })?;
    validate_profile(parsed).map(Some)
}

fn write_profile(path: &Path, profile: &BridgeProfile) -> Result<(), Failure> {
    let valid = validate_profile(profile.clone())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(Failure::io)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
    }
    let tmp = path.with_extension(format!("json.{}.tmp", Uuid::new_v4()));
    let mut payload = serde_json::to_vec(&valid).map_err(|_| client::network())?;
    payload.push(b'\n');
    let res: io::Result<()> = (|| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            let mut f = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&tmp)?;
            f.write_all(&payload)?;
            f.sync_all()?;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        #[cfg(not(unix))]
        {
            std::fs::write(&tmp, &payload)?;
        }
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res.map_err(Failure::io)
}

fn remove_profile(path: &Path, expected: &BridgeProfile) {
    if let Ok(Some(cur)) = read_profile(path)
        && cur.device_id == expected.device_id
        && cur.secret == expected.secret
        && cur.origin == expected.origin
    {
        let _ = std::fs::remove_file(path);
    }
}

fn is_vscode_workbench_url(url: &str) -> bool {
    if !(url.starts_with("vscode-file:") || url.starts_with("file:")) {
        return false;
    }
    let without_query = url.split(&['?', '#'][..]).next().unwrap_or(url);
    let last_seg = without_query.rsplit('/').next().unwrap_or("");
    last_seg.starts_with("workbench") && last_seg.ends_with(".html")
}

async fn fetch_cdp_targets(endpoint: &str) -> Result<Vec<CdpTarget>, Failure> {
    let mut url = validate_loopback_url(endpoint, false)?;
    url.set_path("/json/list");
    let http = client::http(None).await?;
    let resp = http.get(url.clone()).send().await.map_err(|_| {
        Failure {
            name: "CdpConnectError",
            message: format!(
                "CDP接続先 {url} に接続できません。CDPを有効にしたVSCodeが起動しているか、--cdp の接続先を確認してください。"
            ),
            code: 1,
        }
    })?;
    if !resp.status().is_success() {
        return Err(Failure {
            name: "CdpError",
            message: "CDPの対象一覧を取得できません".into(),
            code: 1,
        });
    }
    let bytes = client::response_bytes(resp, 1024 * 1024).await?;
    let list: Value = serde_json::from_slice(&bytes).map_err(|_| Failure {
        name: "CdpError",
        message: "CDPの対象一覧が不正です".into(),
        code: 1,
    })?;
    let arr = list.as_array().ok_or_else(|| Failure {
        name: "CdpError",
        message: "CDPの対象一覧が不正です".into(),
        code: 1,
    })?;
    let mut out = Vec::new();
    for item in arr {
        if item.get("type").and_then(Value::as_str) != Some("page") {
            continue;
        }
        let Some(id) = item.get("id").and_then(Value::as_str) else {
            continue;
        };
        let Some(t_url) = item.get("url").and_then(Value::as_str) else {
            continue;
        };
        let Some(ws_url) = item.get("webSocketDebuggerUrl").and_then(Value::as_str) else {
            continue;
        };
        if !is_vscode_workbench_url(t_url) {
            continue;
        }
        let title = item
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("VSCode")
            .to_owned();
        out.push(CdpTarget {
            id: id.to_owned(),
            title,
            url: t_url.to_owned(),
            ws_url: ws_url.to_owned(),
        });
    }
    Ok(out)
}

async fn connect_raw_ws(
    http_url: Url,
    ca: Option<PathBuf>,
) -> Result<WebSocketStream<reqwest::Upgraded>, Failure> {
    let http = client::http(ca).await?;
    let key = generate_key();
    let resp = http
        .get(http_url)
        .header(header::CONNECTION, "Upgrade")
        .header(header::UPGRADE, "websocket")
        .header(header::SEC_WEBSOCKET_VERSION, "13")
        .header(header::SEC_WEBSOCKET_KEY, &key)
        .send()
        .await
        .map_err(|_| client::network())?;
    if resp.status() != StatusCode::SWITCHING_PROTOCOLS {
        return Err(client::network());
    }
    let upgraded = resp.upgrade().await.map_err(|_| client::network())?;
    let mut cfg = WebSocketConfig::default();
    cfg.max_message_size = Some(WS_MAX_BYTES);
    cfg.max_frame_size = Some(WS_MAX_BYTES);
    Ok(WebSocketStream::from_raw_socket(upgraded, Role::Client, Some(cfg)).await)
}

fn cdp_ws_to_http(ws_url: &str, expected_endpoint: &str) -> Result<Url, Failure> {
    let debug = validate_loopback_url(ws_url, true)?;
    let ep = validate_loopback_url(expected_endpoint, false)?;
    if debug.port_or_known_default() != ep.port_or_known_default() {
        return Err(Failure::input("CDPの接続先が一致しません"));
    }
    let mut http = debug.clone();
    let _ = http.set_scheme("http");
    Ok(http)
}

fn soda_bridge_http_url(origin: &str) -> Result<Url, Failure> {
    let mut url = validate_soda_origin(origin)?;
    url.set_path("/desktop-cdp");
    url.set_query(Some("role=bridge"));
    Ok(url)
}

fn select_target(list: &[CdpTarget], preferred_id: Option<&str>, strict: bool) -> Result<CdpTarget, Failure> {
    if let Some(pid) = preferred_id {
        if let Some(found) = list.iter().find(|t| t.id == pid) {
            return Ok(found.clone());
        }
        if strict {
            return Err(Failure::input("指定されたVSCodeの対象がありません"));
        }
    }
    if list.len() == 1 {
        return Ok(list[0].clone());
    }
    for (idx, t) in list.iter().enumerate() {
        let clean: String = t
            .title
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        println!("{}: {} [{}]", idx + 1, clean, t.id);
    }
    print!("共有するVSCodeの番号（空欄は中止）: ");
    let _ = io::stdout().flush();
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line).map_err(Failure::io)?;
    let trimmed = line.trim();
    let n: usize = trimmed
        .parse()
        .ok()
        .filter(|&n| n >= 1 && n <= list.len())
        .ok_or_else(|| Failure::input("中止しました"))?;
    Ok(list[n - 1].clone())
}

fn input_to_cdp_command(v: &Value, width: u32, height: u32) -> Option<(&'static str, Value)> {
    let obj = v.as_object()?;
    let kind = obj.get("kind")?.as_str()?;
    if kind == "text" {
        let text = obj.get("text")?.as_str()?;
        if text.is_empty() || text.len() > 8192 {
            return None;
        }
        return Some(("Input.insertText", json!({ "text": text })));
    }
    let modifiers = obj.get("modifiers")?.as_u64()?;
    if modifiers > 15 {
        return None;
    }
    if kind == "key" {
        let event = obj.get("event")?.as_str()?;
        if event != "keyDown" && event != "keyUp" {
            return None;
        }
        let key = obj.get("key")?.as_str()?;
        let code = obj.get("code")?.as_str()?;
        let repeat = obj.get("repeat")?.as_bool()?;
        if key.len() > 64 || code.len() > 64 {
            return None;
        }
        let vk: u32 = match key {
            "Enter" => 13,
            "Tab" => 9,
            "Backspace" => 8,
            "Escape" => 27,
            "Delete" => 46,
            "Insert" => 45,
            "Home" => 36,
            "End" => 35,
            "PageUp" => 33,
            "PageDown" => 34,
            "ArrowLeft" => 37,
            "ArrowUp" => 38,
            "ArrowRight" => 39,
            "ArrowDown" => 40,
            "Shift" => 16,
            "Control" => 17,
            "Alt" => 18,
            "Meta" => 91,
            " " => 32,
            k if k.starts_with('F')
                && k[1..].parse::<u32>().ok().is_some_and(|n| (1..=24).contains(&n)) =>
            {
                111 + k[1..].parse::<u32>().unwrap()
            }
            k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => {
                k.as_bytes()[0].to_ascii_uppercase() as u32
            }
            _ => 0,
        };
        let text = if event == "keyDown" && (modifiers & 7) == 0 {
            if key.chars().count() == 1 {
                key
            } else if key == "Enter" {
                "\r"
            } else {
                ""
            }
        } else {
            ""
        };
        return Some((
            "Input.dispatchKeyEvent",
            json!({
                "type": event,
                "key": key,
                "code": code,
                "modifiers": modifiers,
                "autoRepeat": repeat,
                "windowsVirtualKeyCode": vk,
                "text": text,
            }),
        ));
    }
    if kind == "pointer" {
        let event = obj.get("event")?.as_str()?;
        if !matches!(
            event,
            "mousePressed" | "mouseReleased" | "mouseMoved" | "mouseWheel"
        ) {
            return None;
        }
        let x = obj.get("x")?.as_f64()?;
        let y = obj.get("y")?.as_f64()?;
        let button = obj.get("button")?.as_str()?;
        let buttons = obj.get("buttons")?.as_u64()?;
        let click_count = obj.get("clickCount")?.as_u64()?;
        let delta_x = obj.get("deltaX")?.as_f64()?;
        let delta_y = obj.get("deltaY")?.as_f64()?;
        if !x.is_finite()
            || !y.is_finite()
            || x < 0.0
            || y < 0.0
            || (width > 0 && x >= width as f64)
            || (height > 0 && y >= height as f64)
            || !matches!(button, "none" | "left" | "right" | "middle")
            || buttons > 7
            || click_count > 3
            || !delta_x.is_finite()
            || !delta_y.is_finite()
            || !(-10000.0..=10000.0).contains(&delta_x)
            || !(-10000.0..=10000.0).contains(&delta_y)
        {
            return None;
        }
        return Some((
            "Input.dispatchMouseEvent",
            json!({
                "type": event,
                "x": x,
                "y": y,
                "button": button,
                "buttons": buttons,
                "modifiers": modifiers,
                "clickCount": click_count,
                "deltaX": delta_x,
                "deltaY": delta_y,
            }),
        ));
    }
    None
}

enum CdpAction {
    Ack(u64),
    Control(bool),
    Viewport(Option<(u16, u16)>),
    Input(Value),
    Stop,
}

async fn run_cdp_capture_task(
    cdp_http_url: Url,
    share_id: Option<String>,
    allow_input: bool,
    allow_fit: bool,
    tx_soda: mpsc::Sender<Value>,
    mut rx_action: mpsc::Receiver<CdpAction>,
) {
    let Ok(mut cdp_ws) = connect_raw_ws(cdp_http_url, None).await else {
        if let Some(sid) = share_id {
            let _ = tx_soda.send(json!({ "type": "stopped", "shareId": sid })).await;
        }
        return;
    };
    let mut next_id = 1u64;
    async fn send_cdp(
        ws: &mut WebSocketStream<reqwest::Upgraded>,
        id: &mut u64,
        method: &str,
        params: Value,
    ) -> u64 {
        let req_id = *id;
        *id += 1;
        let payload = json!({ "id": req_id, "method": method, "params": params }).to_string();
        let _ = ws.send(Message::Text(payload.into())).await;
        req_id
    }

    let _ = send_cdp(&mut cdp_ws, &mut next_id, "Page.enable", json!({})).await;
    let _ = send_cdp(
        &mut cdp_ws,
        &mut next_id,
        "Page.startScreencast",
        json!({
            "format": "jpeg",
            "quality": 80,
            "maxWidth": 1920,
            "maxHeight": 1200,
            "everyNthFrame": 1
        }),
    )
    .await;

    let mut seq = 0u64;
    let mut pending_ack = false;
    let mut last_sent = Instant::now() - Duration::from_secs(1);
    let mut latest_frame: Option<(String, u32, u32)> = None;
    let mut width = 1280u32;
    let mut height = 800u32;
    let mut control = false;
    let mut viewport_applied = false;
    let mut tick = tokio::time::interval(Duration::from_millis(50));
    let mut cdp_ping = tokio::time::interval(Duration::from_secs(2));
    cdp_ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            _ = cdp_ping.tick() => {
                if tokio::time::timeout(
                    Duration::from_secs(2),
                    cdp_ws.send(Message::Ping(Vec::new().into())),
                )
                .await
                .map_or(true, |r| r.is_err())
                {
                    break;
                }
            }
            _ = tick.tick() => {
                if !pending_ack && last_sent.elapsed() >= Duration::from_millis(100)
                    && let Some((data, w, h)) = latest_frame.take()
                {
                    seq += 1;
                    pending_ack = true;
                    last_sent = Instant::now();
                    let mut msg = json!({
                        "type": "frame",
                        "seq": seq,
                        "width": w.clamp(1, 32768),
                        "height": h.clamp(1, 32768),
                        "data": data,
                    });
                    if let Some(sid) = &share_id {
                        msg["shareId"] = json!(sid);
                    }
                    if tx_soda.send(msg).await.is_err() {
                        break;
                    }
                }
            }
            action = rx_action.recv() => {
                let Some(action) = action else { break; };
                match action {
                    CdpAction::Stop => break,
                    CdpAction::Ack(ack_seq) => {
                        if ack_seq == seq {
                            pending_ack = false;
                        }
                    }
                    CdpAction::Control(en) => {
                        control = allow_input && en;
                        let _ = send_cdp(
                            &mut cdp_ws,
                            &mut next_id,
                            "Emulation.setFocusEmulationEnabled",
                            json!({ "enabled": control }),
                        )
                        .await;
                        if !control && viewport_applied {
                            viewport_applied = false;
                            let _ = send_cdp(
                                &mut cdp_ws,
                                &mut next_id,
                                "Emulation.clearDeviceMetricsOverride",
                                json!({}),
                            )
                            .await;
                        }
                    }
                    CdpAction::Viewport(size) => {
                        if allow_fit && control {
                            match size {
                                Some((w, h)) if (160..=4096).contains(&w) && (120..=2400).contains(&h) => {
                                    viewport_applied = true;
                                    width = u32::from(w);
                                    height = u32::from(h);
                                    let _ = send_cdp(
                                        &mut cdp_ws,
                                        &mut next_id,
                                        "Emulation.setDeviceMetricsOverride",
                                        json!({
                                            "width": w,
                                            "height": h,
                                            "deviceScaleFactor": 0,
                                            "mobile": false
                                        }),
                                    )
                                    .await;
                                }
                                None if viewport_applied => {
                                    viewport_applied = false;
                                    let _ = send_cdp(
                                        &mut cdp_ws,
                                        &mut next_id,
                                        "Emulation.clearDeviceMetricsOverride",
                                        json!({}),
                                    )
                                    .await;
                                }
                                _ => {}
                            }
                        }
                    }
                    CdpAction::Input(inp) => {
                        if allow_input && control
                            && let Some((method, params)) = input_to_cdp_command(&inp, width, height)
                        {
                            let _ = send_cdp(&mut cdp_ws, &mut next_id, method, params).await;
                        }
                    }
                }
            }
            msg = cdp_ws.next() => {
                let Some(Ok(msg)) = msg else { break; };
                if matches!(msg, Message::Close(_)) {
                    break;
                }
                let Message::Text(text) = msg else { continue; };
                let Ok(val) = serde_json::from_str::<Value>(&text) else { continue; };
                let Some(method) = val.get("method").and_then(Value::as_str) else { continue; };
                if method == "Page.screencastFrame" {
                    let params = &val["params"];
                    if let Some(session_id) = params.get("sessionId").and_then(Value::as_u64) {
                        let _ = send_cdp(
                            &mut cdp_ws,
                            &mut next_id,
                            "Page.screencastFrameAck",
                            json!({ "sessionId": session_id }),
                        )
                        .await;
                    }
                    if let Some(data) = params.get("data").and_then(Value::as_str)
                        && data.len() <= MAX_FRAME_BYTES
                    {
                        let meta = &params["metadata"];
                        let w = meta
                            .get("deviceWidth")
                            .and_then(Value::as_f64)
                            .map(|v| v.ceil() as u32)
                            .filter(|&v| v >= 1 && v <= 32768)
                            .unwrap_or(width);
                        let h = meta
                            .get("deviceHeight")
                            .and_then(Value::as_f64)
                            .map(|v| v.ceil() as u32)
                            .filter(|&v| v >= 1 && v <= 32768)
                            .unwrap_or(height);
                        width = w;
                        height = h;
                        latest_frame = Some((data.to_owned(), w, h));
                    }
                } else if method == "Inspector.detached"
                    || (method == "Page.frameNavigated"
                        && val["params"]["frame"]["parentId"].is_null())
                {
                    break;
                }
            }
        }
    }

    if viewport_applied {
        let _ = send_cdp(
            &mut cdp_ws,
            &mut next_id,
            "Emulation.clearDeviceMetricsOverride",
            json!({}),
        )
        .await;
    }
    let _ = send_cdp(
        &mut cdp_ws,
        &mut next_id,
        "Emulation.setFocusEmulationEnabled",
        json!({ "enabled": false }),
    )
    .await;
    let _ = send_cdp(&mut cdp_ws, &mut next_id, "Page.stopScreencast", json!({})).await;
    let _ = cdp_ws.close(None).await;
    if let Some(sid) = share_id {
        let _ = tx_soda
            .send(json!({ "type": "stopped", "shareId": sid }))
            .await;
    }
}

async fn execute(opts: Options) -> Result<(), Failure> {
    let initial = opts.soda.is_some() || opts.token.is_some();
    let mut profile = if !initial && !opts.list {
        read_profile(&opts.profile_path)?
    } else {
        None
    };
    if profile.is_some()
        && (opts.cdp.is_some()
            || opts.target.is_some()
            || opts.allow_input
            || opts.allow_fit
            || opts.remember)
    {
        return Err(Failure::input(
            "保存設定での起動には --profile 以外を指定しないでください。許可を変更する場合はブラウザで登録解除して再登録してください",
        ));
    }
    let endpoint = profile
        .as_ref()
        .map(|p| p.endpoint.clone())
        .or_else(|| opts.cdp.clone())
        .unwrap_or_else(|| "http://127.0.0.1:9222".to_owned());
    let list = fetch_cdp_targets(&endpoint).await?;
    if list.is_empty() {
        return Err(Failure {
            name: "CdpTargetNotFound",
            message: "VSCodeのworkbenchが見つかりません。CDP有効で起動済みのVSCodeを指定してください（自動起動はしません）".into(),
            code: 1,
        });
    }
    if opts.list {
        let summary: Vec<Value> = list
            .iter()
            .map(|t| json!({ "id": t.id, "title": t.title, "url": t.url }))
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&summary).unwrap_or_default()
        );
        return Ok(());
    }
    if profile.is_none() && !opts.token.as_deref().is_some_and(is_hex64) {
        return Err(Failure::input("接続コマンドの一回限りのtokenが必要です"));
    }
    let origin_raw = profile
        .as_ref()
        .map(|p| p.origin.clone())
        .or_else(|| opts.soda.clone())
        .ok_or_else(|| Failure::input("--soda URL が必要です"))?;
    let origin = validate_soda_origin(&origin_raw)?
        .origin()
        .ascii_serialization();
    let preferred_target = profile
        .as_ref()
        .map(|p| p.target_id.as_str())
        .or(opts.target.as_deref());
    let target = select_target(&list, preferred_target, profile.is_none() && opts.target.is_some())?;
    let _ = cdp_ws_to_http(&target.ws_url, &endpoint)?;

    if profile.is_some() || opts.remember {
        if let Some(p) = profile.as_mut()
            && p.target_id != target.id
        {
            p.target_id = target.id.clone();
            write_profile(&opts.profile_path, p)?;
        }
        let allow_input = profile.as_ref().map(|p| p.allow_input).unwrap_or(opts.allow_input);
        let allow_fit = profile.as_ref().map(|p| p.allow_fit).unwrap_or(opts.allow_fit);
        return run_resident(
            profile,
            opts.profile_path,
            opts.token,
            origin,
            endpoint,
            target,
            allow_input,
            allow_fit,
            opts.ca_file,
        )
        .await;
    }

    run_oneshot(
        origin,
        opts.token.unwrap(),
        endpoint,
        target,
        opts.allow_input,
        opts.allow_fit,
        opts.ca_file,
    )
    .await
}

async fn run_oneshot(
    origin: String,
    token: String,
    endpoint: String,
    target: CdpTarget,
    allow_input: bool,
    allow_fit: bool,
    ca_file: Option<PathBuf>,
) -> Result<(), Failure> {
    let cdp_http = cdp_ws_to_http(&target.ws_url, &endpoint)?;
    let bridge_url = soda_bridge_http_url(&origin)?;
    let mut ws = connect_raw_ws(bridge_url, ca_file).await?;
    let title: String = target.title.chars().take(256).collect();
    let hello = json!({
        "type": "hello",
        "token": token,
        "title": title,
        "allowInput": allow_input,
        "allowFit": allow_fit,
    });
    ws.send(Message::Text(hello.to_string().into()))
        .await
        .map_err(|_| client::network())?;

    let (tx_out, mut rx_out) = mpsc::channel::<Value>(16);
    let mut tx_out = Some(tx_out);
    let mut tx_action: Option<mpsc::Sender<CdpAction>> = None;
    let mut paired = false;
    let auth_deadline = tokio::time::sleep(Duration::from_secs(10));
    tokio::pin!(auth_deadline);

    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => break,
            _ = &mut auth_deadline, if !paired => {
                eprintln!("共有元を接続できませんでした");
                break;
            }
            out = rx_out.recv(), if paired => {
                let Some(out_msg) = out else {
                    break;
                };
                if ws.send(Message::Text(out_msg.to_string().into())).await.is_err() {
                    break;
                }
            }
            incoming = ws.next() => {
                let Some(Ok(msg)) = incoming else { break; };
                match msg {
                    Message::Text(text) => {
                        let Ok(val) = serde_json::from_str::<Value>(&text) else { break; };
                        match val.get("type").and_then(Value::as_str) {
                            Some("paired") if !paired => {
                                paired = true;
                                if allow_input {
                                    eprintln!("接続しました。ブラウザで操作を許可できます。");
                                } else {
                                    eprintln!("閲覧専用で接続しました");
                                }
                                let (atx, arx) = mpsc::channel::<CdpAction>(32);
                                tx_action = Some(atx);
                                if let Some(sender) = tx_out.take() {
                                    tokio::spawn(run_cdp_capture_task(
                                        cdp_http.clone(),
                                        None,
                                        allow_input,
                                        allow_fit,
                                        sender,
                                        arx,
                                    ));
                                }
                            }
                            Some("ack") if paired => {
                                if let (Some(tx), Some(s)) = (&tx_action, val.get("seq").and_then(Value::as_u64)) {
                                    let _ = tx.try_send(CdpAction::Ack(s));
                                }
                            }
                            Some("control") if paired => {
                                if let Some(tx) = &tx_action {
                                    let en = val.get("enabled").and_then(Value::as_bool).unwrap_or(false);
                                    let _ = tx.try_send(CdpAction::Control(allow_input && en));
                                }
                            }
                            Some("viewport") if paired && allow_fit => {
                                if let Some(tx) = &tx_action {
                                    let size = parse_viewport(&val["size"]);
                                    let _ = tx.try_send(CdpAction::Viewport(size));
                                }
                            }
                            Some("input") if paired && allow_input => {
                                if let Some(tx) = &tx_action {
                                    let _ = tx.try_send(CdpAction::Input(val["input"].clone()));
                                }
                            }
                            _ => {}
                        }
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
        }
    }
    if let Some(tx) = tx_action {
        let _ = tx.send(CdpAction::Stop).await;
    }
    let _ = ws.close(None).await;
    Ok(())
}

fn parse_viewport(v: &Value) -> Option<(u16, u16)> {
    let obj = v.as_object()?;
    let w = obj.get("width")?.as_u64().and_then(|n| u16::try_from(n).ok())?;
    let h = obj.get("height")?.as_u64().and_then(|n| u16::try_from(n).ok())?;
    Some((w, h))
}

#[allow(clippy::too_many_arguments)]
async fn run_resident(
    mut profile: Option<BridgeProfile>,
    profile_path: PathBuf,
    token: Option<String>,
    origin: String,
    endpoint: String,
    target: CdpTarget,
    allow_input: bool,
    allow_fit: bool,
    ca_file: Option<PathBuf>,
) -> Result<(), Failure> {
    let mut attempts = 0u32;
    loop {
        let bridge_url = soda_bridge_http_url(&origin)?;
        let ws_res = connect_raw_ws(bridge_url, ca_file.clone()).await;
        let mut ws = match ws_res {
            Ok(ws) => ws,
            Err(_) => {
                if profile.is_none() {
                    return Err(client::network());
                }
                let delay = Duration::from_secs((1u64 << attempts.min(4)).min(10));
                attempts = attempts.saturating_add(1);
                eprintln!("接続が切れました。再接続を待ちます");
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => return Ok(()),
                    _ = tokio::time::sleep(delay) => continue,
                }
            }
        };

        let title: String = target.title.chars().take(256).collect();
        let first = if let Some(p) = &profile {
            json!({
                "type": "resume",
                "deviceId": p.device_id,
                "secret": p.secret,
                "title": title,
                "allowInput": allow_input,
                "allowFit": allow_fit,
            })
        } else {
            json!({
                "type": "hello",
                "token": token.as_deref().unwrap_or(""),
                "title": title,
                "allowInput": allow_input,
                "allowFit": allow_fit,
                "remember": true,
            })
        };
        if ws.send(Message::Text(first.to_string().into())).await.is_err() {
            if profile.is_none() {
                return Err(client::network());
            }
            continue;
        }

        let (tx_out, mut rx_out) = mpsc::channel::<Value>(16);
        let mut active: Option<(String, mpsc::Sender<CdpAction>)> = None;
        let mut authenticated = false;
        let mut forbidden = false;
        let mut stopping = false;
        let auth_deadline = tokio::time::sleep(Duration::from_secs(10));
        tokio::pin!(auth_deadline);

        loop {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {
                    stopping = true;
                    break;
                }
                _ = &mut auth_deadline, if !authenticated => {
                    break;
                }
                Some(out_msg) = rx_out.recv() => {
                    if ws.send(Message::Text(out_msg.to_string().into())).await.is_err() {
                        break;
                    }
                }
                incoming = ws.next() => {
                    let Some(Ok(msg)) = incoming else { break; };
                    match msg {
                        Message::Text(text) => {
                            let Ok(val) = serde_json::from_str::<Value>(&text) else { break; };
                            match val.get("type").and_then(Value::as_str) {
                                Some("registered") if profile.is_none() && !authenticated => {
                                    let Some(dev_id) = val.get("deviceId").and_then(Value::as_str) else { break; };
                                    let Some(sec) = val.get("secret").and_then(Value::as_str) else { break; };
                                    let saved = BridgeProfile {
                                        version: 1,
                                        origin: origin.clone(),
                                        endpoint: endpoint.clone(),
                                        device_id: dev_id.to_owned(),
                                        secret: sec.to_owned(),
                                        target_id: target.id.clone(),
                                        allow_input,
                                        allow_fit,
                                    };
                                    if write_profile(&profile_path, &saved).is_err() {
                                        eprintln!("ブリッジ設定を保存できませんでした。ブラウザで登録を解除してやり直してください");
                                        break;
                                    }
                                    profile = Some(saved);
                                    authenticated = true;
                                    attempts = 0;
                                    eprintln!("登録を保存しました。次回は sodactl cdp-bridge だけで接続できます");
                                }
                                Some("ready") => {
                                    authenticated = true;
                                    attempts = 0;
                                    eprintln!("接続済み。ブラウザから共有を開始できます");
                                }
                                Some("start") if authenticated && active.is_none() => {
                                    let Some(share_id) = val.get("shareId").and_then(Value::as_str) else { break; };
                                    let fresh = fetch_cdp_targets(&endpoint).await.ok().and_then(|list| {
                                        list.into_iter().find(|t| t.id == target.id)
                                    });
                                    let Some(selected) = fresh else {
                                        eprintln!("選択したVSCodeがありません。ブリッジを再実行して選び直してください");
                                        let _ = tx_out.send(json!({ "type": "stopped", "shareId": share_id })).await;
                                        continue;
                                    };
                                    let Ok(cdp_http) = cdp_ws_to_http(&selected.ws_url, &endpoint) else {
                                        let _ = tx_out.send(json!({ "type": "stopped", "shareId": share_id })).await;
                                        continue;
                                    };
                                    let (atx, arx) = mpsc::channel::<CdpAction>(32);
                                    active = Some((share_id.to_owned(), atx));
                                    tokio::spawn(run_cdp_capture_task(
                                        cdp_http,
                                        Some(share_id.to_owned()),
                                        allow_input,
                                        allow_fit,
                                        tx_out.clone(),
                                        arx,
                                    ));
                                }
                                Some("stop") => {
                                    if let Some((sid, tx)) = active.take() {
                                        let _ = tx.send(CdpAction::Stop).await;
                                        let _ = tx_out.send(json!({ "type": "stopped", "shareId": sid })).await;
                                    }
                                }
                                Some("ack") => {
                                    if let (Some((sid, tx)), Some(s)) = (&active, val.get("seq").and_then(Value::as_u64))
                                        && val.get("shareId").and_then(Value::as_str) == Some(sid.as_str())
                                    {
                                        let _ = tx.try_send(CdpAction::Ack(s));
                                    }
                                }
                                Some("control") => {
                                    if let Some((sid, tx)) = &active
                                        && val.get("shareId").and_then(Value::as_str) == Some(sid.as_str())
                                    {
                                        let en = val.get("enabled").and_then(Value::as_bool).unwrap_or(false);
                                        let _ = tx.try_send(CdpAction::Control(allow_input && en));
                                    }
                                }
                                Some("viewport") if allow_fit => {
                                    if let Some((sid, tx)) = &active
                                        && val.get("shareId").and_then(Value::as_str) == Some(sid.as_str())
                                    {
                                        let _ = tx.try_send(CdpAction::Viewport(parse_viewport(&val["size"])));
                                    }
                                }
                                Some("input") if allow_input => {
                                    if let Some((sid, tx)) = &active
                                        && val.get("shareId").and_then(Value::as_str) == Some(sid.as_str())
                                    {
                                        let _ = tx.try_send(CdpAction::Input(val["input"].clone()));
                                    }
                                }
                                _ => {}
                            }
                        }
                        Message::Close(frame) => {
                            if frame.as_ref().is_some_and(|f| u16::from(f.code) == 4403) {
                                forbidden = true;
                            }
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }

        if let Some((_, tx)) = active.take() {
            let _ = tx.send(CdpAction::Stop).await;
        }
        let _ = ws.close(None).await;

        if forbidden {
            if let Some(p) = &profile {
                remove_profile(&profile_path, p);
            }
            eprintln!("登録が解除されました。ブラウザで新しい接続コマンドを発行してください");
            return Ok(());
        }
        if stopping {
            return Ok(());
        }
        if profile.is_none() {
            return Err(Failure {
                name: "AuthFailed",
                code: 1,
                message: "接続トークンが無効または期限切れです。ブラウザで「共有元を接続」を押し、最新のコマンドをコピーして再実行してください".to_owned(),
            });
        }
        let delay = Duration::from_secs((1u64 << attempts.min(4)).min(10));
        attempts = attempts.saturating_add(1);
        eprintln!("接続が切れました。再接続を待ちます");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => return Ok(()),
            _ = tokio::time::sleep(delay) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_loopback_origin_and_input_commands() {
        assert!(validate_loopback_url("http://127.0.0.1:9222", false).is_ok());
        assert!(validate_loopback_url("http://example.com:9222", false).is_err());
        assert!(validate_soda_origin("https://sodashitsu.tailbfd8b4.ts.net:8443").is_ok());
        assert!(validate_soda_origin("http://127.0.0.1:7780").is_ok());
        assert!(validate_soda_origin("http://example.com:7780").is_err());
        assert!(is_vscode_workbench_url("vscode-file://vscode-app/out/vs/code/electron-sandbox/workbench/workbench.html"));
        assert!(!is_vscode_workbench_url("https://example.com/workbench.html"));
        let (method, params) = input_to_cdp_command(
            &json!({"kind":"key","event":"keyDown","key":"Enter","code":"Enter","modifiers":0,"repeat":false}),
            1280,
            800,
        )
        .unwrap();
        assert_eq!(method, "Input.dispatchKeyEvent");
        assert_eq!(params["windowsVirtualKeyCode"], 13);
        assert_eq!(params["text"], "\r");
    }

    #[test]
    fn parses_cdp_bridge_flags() {
        let args: Vec<OsString> = [
            "--soda",
            "https://sodashitsu.tailbfd8b4.ts.net:8443",
            "--token",
            "05edb63a483c9b8d7f43d10fc6ed17239fe47802fd5a92b5b81188697b742186",
            "--remember",
            "--allow-input",
            "--allow-fit",
        ]
        .iter()
        .map(OsString::from)
        .collect();
        let parsed = parse_args(&args).unwrap();
        assert!(parsed.remember);
        assert!(parsed.allow_input);
        assert!(parsed.allow_fit);
        assert_eq!(
            parsed.soda.as_deref(),
            Some("https://sodashitsu.tailbfd8b4.ts.net:8443")
        );
    }
}
