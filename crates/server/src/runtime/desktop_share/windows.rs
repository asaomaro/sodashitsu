//! Native Windows desktop share backend using Windows .NET System.Drawing + Win32 user32 input.
use crate::runtime::Shared;
use axum::extract::ws::{Message, WebSocket};
use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::StreamExt;
use serde::Deserialize;
use sodashitsu_protocol::desktop_view::{
    ClipboardOperation, FrameInfo, Input, JPEG_BYTES, PointerEvent, ViewerMessage,
};
use std::{
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    sync::OwnedSemaphorePermit,
};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(target_os = "linux")]
pub(super) const WSL_POWERSHELL: &str =
    "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe";

const HELPER_SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class SodaWinInput {
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, int dx, int dy, int dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
"@
[void][SodaWinInput]::SetProcessDPIAware()
$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$screenW = [int]$bounds.Width
$screenH = [int]$bounds.Height
$targetW = [Math]::Min($screenW, [Math]::Max(320, [int]$env:SODA_DS_WIDTH))
$targetH = [Math]::Max(1, [int][Math]::Round($screenH * ($targetW / [double]$screenW)))
$fps = [Math]::Min(30, [Math]::Max(1, [int]$env:SODA_DS_FPS))
$quality = [long][Math]::Min(90, [Math]::Max(20, [int]$env:SODA_DS_QUALITY))
$intervalMs = [int][Math]::Max(33, [Math]::Round(1000.0 / $fps))
$jpegCodec = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object { $_.MimeType -eq 'image/jpeg' } | Select-Object -First 1
$encParams = New-Object System.Drawing.Imaging.EncoderParameters(1)
$encParams.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter([System.Drawing.Imaging.Encoder]::Quality, $quality)

$readyJson = @{ type = 'ready'; width = $targetW; height = $targetH; screenW = $screenW; screenH = $screenH } | ConvertTo-Json -Compress
[Console]::Out.WriteLine($readyJson)
[Console]::Out.Flush()

$stdin = New-Object System.IO.StreamReader([Console]::OpenStandardInput(), [System.Text.Encoding]::UTF8)
$readTask = $stdin.ReadLineAsync()
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$nextCapture = 0L

function Invoke-WinInput($msg) {
    $kind = $msg.kind
    if ($kind -eq 'pointer') {
        $x = [int][Math]::Round([double]$msg.x * ($screenW - 1))
        $y = [int][Math]::Round([double]$msg.y * ($screenH - 1))
        [void][SodaWinInput]::SetCursorPos($x, $y)
        $ev = $msg.event
        $btn = [int]$msg.button
        if ($ev -eq 'down') {
            $flag = if ($btn -eq 2) { 0x0008 } elseif ($btn -eq 1) { 0x0020 } else { 0x0002 }
            [SodaWinInput]::mouse_event($flag, 0, 0, 0, [UIntPtr]::Zero)
        } elseif ($ev -eq 'up') {
            $flag = if ($btn -eq 2) { 0x0010 } elseif ($btn -eq 1) { 0x0040 } else { 0x0004 }
            [SodaWinInput]::mouse_event($flag, 0, 0, 0, [UIntPtr]::Zero)
        }
    } elseif ($kind -eq 'wheel') {
        $delta = [int]$msg.delta
        [SodaWinInput]::mouse_event(0x0800, 0, 0, (-$delta * 120), [UIntPtr]::Zero)
    } elseif ($kind -eq 'key') {
        $vk = [int]$msg.vk
        if ($vk -gt 0 -and $vk -lt 256) {
            $flags = if ($msg.down) { 0 } else { 2 }
            [SodaWinInput]::keybd_event([byte]$vk, 0, [uint32]$flags, [UIntPtr]::Zero)
        }
    } elseif ($kind -eq 'text') {
        $txt = [string]$msg.text
        if ($txt.Length -gt 0) {
            $escaped = $txt -replace '([+^%~(){}\[\]])', '{$1}'
            [System.Windows.Forms.SendKeys]::SendWait($escaped)
        }
    }
}

$srcBmp = New-Object System.Drawing.Bitmap($screenW, $screenH)
$srcG = [System.Drawing.Graphics]::FromImage($srcBmp)
$dstBmp = New-Object System.Drawing.Bitmap($targetW, $targetH)
$dstG = [System.Drawing.Graphics]::FromImage($dstBmp)
$dstG.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::Bilinear

try {
    while ($true) {
        while ($readTask.IsCompleted) {
            $line = $readTask.Result
            if ($null -eq $line) { return }
            $readTask = $stdin.ReadLineAsync()
            if ($line.Length -gt 0) {
                try {
                    $cmd = $line | ConvertFrom-Json
                    if ($cmd.type -eq 'stop') { return }
                    elseif ($cmd.type -eq 'input') {
                        Invoke-WinInput $cmd.input
                    } elseif ($cmd.type -eq 'clipboard_read') {
                        $txt = ''
                        try { if ([System.Windows.Forms.Clipboard]::ContainsText()) { $txt = [System.Windows.Forms.Clipboard]::GetText() } } catch {}
                        $resp = @{ type = 'clipboard_result'; id = [long]$cmd.id; ok = $true; text = $txt } | ConvertTo-Json -Compress
                        [Console]::Out.WriteLine($resp)
                        [Console]::Out.Flush()
                    } elseif ($cmd.type -eq 'clipboard_write') {
                        $ok = $false
                        try { [System.Windows.Forms.Clipboard]::SetText([string]$cmd.text); $ok = $true } catch {}
                        $resp = @{ type = 'clipboard_result'; id = [long]$cmd.id; ok = $ok } | ConvertTo-Json -Compress
                        [Console]::Out.WriteLine($resp)
                        [Console]::Out.Flush()
                    }
                } catch {}
            }
        }
        $now = $sw.ElapsedMilliseconds
        if ($now -ge $nextCapture) {
            $t0 = $sw.ElapsedMilliseconds
            try { $srcG.CopyFromScreen($bounds.X, $bounds.Y, 0, 0, $bounds.Size) } catch {}
            $t1 = $sw.ElapsedMilliseconds
            $dstG.DrawImage($srcBmp, 0, 0, $targetW, $targetH)
            $ms = New-Object System.IO.MemoryStream
            $dstBmp.Save($ms, $jpegCodec, $encParams)
            $b64 = [Convert]::ToBase64String($ms.ToArray())
            $ms.Dispose()
            $t2 = $sw.ElapsedMilliseconds
            $frameJson = @{ type = 'frame'; width = $targetW; height = $targetH; captureMs = ($t1 - $t0); encodeMs = ($t2 - $t1); data = $b64 } | ConvertTo-Json -Compress
            [Console]::Out.WriteLine($frameJson)
            [Console]::Out.Flush()
            $nextCapture = $sw.ElapsedMilliseconds + $intervalMs
        } else {
            [System.Threading.Thread]::Sleep([Math]::Min(15, [int]($nextCapture - $now)))
        }
    }
} finally {
    $dstG.Dispose(); $dstBmp.Dispose(); $srcG.Dispose(); $srcBmp.Dispose()
}
"#;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum HelperEvent {
    Ready {
        width: u16,
        height: u16,
    },
    Frame {
        width: u16,
        height: u16,
        #[serde(rename = "captureMs")]
        capture_ms: u32,
        #[serde(rename = "encodeMs")]
        encode_ms: u32,
        data: String,
    },
    ClipboardResult {
        id: u64,
        ok: bool,
        text: Option<String>,
    },
}

fn dom_code_to_vk(code: &str) -> u8 {
    if code.len() == 4 && code.starts_with("Key") {
        let ch = code.as_bytes()[3];
        if ch.is_ascii_uppercase() {
            return ch;
        }
    }
    if code.len() == 6 && code.starts_with("Digit") {
        let ch = code.as_bytes()[5];
        if ch.is_ascii_digit() {
            return ch;
        }
    }
    if let Some(num) = code.strip_prefix('F').and_then(|s| s.parse::<u8>().ok())
        && (1..=24).contains(&num)
    {
        return 0x6F + num;
    }
    match code {
        "Backspace" => 0x08,
        "Tab" => 0x09,
        "Enter" | "NumpadEnter" => 0x0D,
        "ShiftLeft" | "ShiftRight" => 0x10,
        "ControlLeft" | "ControlRight" => 0x11,
        "AltLeft" | "AltRight" => 0x12,
        "Pause" => 0x13,
        "CapsLock" => 0x14,
        "Escape" => 0x1B,
        "Space" => 0x20,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "End" => 0x23,
        "Home" => 0x24,
        "ArrowLeft" => 0x25,
        "ArrowUp" => 0x26,
        "ArrowRight" => 0x27,
        "ArrowDown" => 0x28,
        "PrintScreen" => 0x2C,
        "Insert" => 0x2D,
        "Delete" => 0x2E,
        "MetaLeft" => 0x5B,
        "MetaRight" => 0x5C,
        "ContextMenu" => 0x5D,
        "Minus" => 0xBD,
        "Equal" => 0xBB,
        "BracketLeft" => 0xDB,
        "BracketRight" => 0xDD,
        "Backslash" => 0xDC,
        "Semicolon" => 0xBA,
        "Quote" => 0xDE,
        "Backquote" => 0xC0,
        "Comma" => 0xBC,
        "Period" => 0xBE,
        "Slash" => 0xBF,
        _ => 0,
    }
}

async fn send_json(socket: &mut WebSocket, value: serde_json::Value) -> Result<(), ()> {
    tokio::time::timeout(
        Duration::from_secs(5),
        socket.send(Message::Text(value.to_string().into())),
    )
    .await
    .map_err(|_| ())?
    .map_err(|_| ())
}

async fn send_binary(socket: &mut WebSocket, bytes: Vec<u8>) -> Result<(), ()> {
    tokio::time::timeout(
        Duration::from_secs(5),
        socket.send(Message::Binary(bytes.into())),
    )
    .await
    .map_err(|_| ())?
    .map_err(|_| ())
}

pub(super) async fn run_windows(
    mut socket: WebSocket,
    shared: Arc<Shared>,
    grant: crate::runtime::lifecycle::ConnectionGrant,
    permit: OwnedSemaphorePermit,
) {
    let _permit = permit;
    let initial = tokio::time::timeout(Duration::from_secs(5), socket.next()).await;
    let Some(Ok(Message::Text(text))) = initial.ok().flatten() else {
        return;
    };
    let Ok(ViewerMessage::Start { options, .. }) = ViewerMessage::parse(text.as_bytes()) else {
        return;
    };
    if !options.valid() {
        return;
    }
    let settings_rx = shared.desktop_settings.observe_current();
    let snapshot = settings_rx.borrow().clone();
    if !snapshot.policy.enabled || grant.check().is_err() {
        let _ = send_json(
            &mut socket,
            serde_json::json!({"type":"error","message":"接続先のデスクトップ共有は利用できないか使用中です"}),
        )
        .await;
        return;
    }
    let allow_input = snapshot.policy.allow_input;
    let allow_clipboard = snapshot.policy.allow_clipboard;

    let encoded_script = {
        let utf16: Vec<u8> = HELPER_SCRIPT
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        STANDARD.encode(utf16)
    };
    let mut cmd = {
        #[cfg(target_os = "windows")]
        {
            let mut c = Command::new("powershell.exe");
            c.creation_flags(CREATE_NO_WINDOW);
            c
        }
        #[cfg(target_os = "linux")]
        {
            let mut c = Command::new(WSL_POWERSHELL);
            let mut wslenv = std::env::var("WSLENV").unwrap_or_default();
            for entry in ["SODA_DS_WIDTH/w", "SODA_DS_FPS/w", "SODA_DS_QUALITY/w"] {
                if !wslenv.split(':').any(|item| item == entry) {
                    if !wslenv.is_empty() {
                        wslenv.push(':');
                    }
                    wslenv.push_str(entry);
                }
            }
            c.env("WSLENV", wslenv);
            c
        }
    };
    let mut child = match cmd
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-STA",
            "-EncodedCommand",
            &encoded_script,
        ])
        .env("SODA_DS_WIDTH", options.width.to_string())
        .env("SODA_DS_FPS", options.fps.to_string())
        .env("SODA_DS_QUALITY", options.quality.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(child) => child,
        Err(_) => {
            let _ = send_json(
                &mut socket,
                serde_json::json!({"type":"error","message":"Windowsデスクトップ共有ヘルパーを起動できませんでした"}),
            )
            .await;
            return;
        }
    };

    let mut stdin = match child.stdin.take() {
        Some(s) => s,
        None => return,
    };
    let stdout = match child.stdout.take() {
        Some(s) => s,
        None => return,
    };
    let mut lines = BufReader::new(stdout).lines();

    let mut seq = 0u64;
    let mut last_input_seq = 0u64;
    let mut control_enabled = false;
    let mut clipboard_enabled = false;
    let mut tick = tokio::time::interval(Duration::from_millis(500));

    loop {
        tokio::select! {
            _ = tick.tick() => {
                if grant.check().is_err() || !settings_rx.borrow().policy.enabled {
                    break;
                }
            }
            next = socket.next() => {
                let Some(Ok(Message::Text(text))) = next else { break };
                let Ok(input) = ViewerMessage::parse(text.as_bytes()) else { break };
                match input {
                    ViewerMessage::Ack { .. } => {}
                    ViewerMessage::Control { enabled } => {
                        control_enabled = enabled && allow_input;
                        if send_json(&mut socket, serde_json::json!({"type":"control","enabled":control_enabled})).await.is_err() {
                            break;
                        }
                    }
                    ViewerMessage::Release => {
                        control_enabled = false;
                        if send_json(&mut socket, serde_json::json!({"type":"control","enabled":false})).await.is_err() {
                            break;
                        }
                    }
                    ViewerMessage::Input { seq: in_seq, input } => {
                        if control_enabled && allow_input {
                            last_input_seq = in_seq;
                            let payload = match input {
                                Input::Pointer { x, y, event, button } => {
                                    let ev = match event {
                                        PointerEvent::Move => "move",
                                        PointerEvent::Down => "down",
                                        PointerEvent::Up => "up",
                                    };
                                    serde_json::json!({"type":"input","input":{"kind":"pointer","x":x,"y":y,"event":ev,"button":button}})
                                }
                                Input::Wheel { delta } => {
                                    serde_json::json!({"type":"input","input":{"kind":"wheel","delta":delta}})
                                }
                                Input::Key { code, down } => {
                                    let vk = dom_code_to_vk(&code);
                                    serde_json::json!({"type":"input","input":{"kind":"key","vk":vk,"down":down}})
                                }
                                Input::Text { text } => {
                                    serde_json::json!({"type":"input","input":{"kind":"text","text":text}})
                                }
                            };
                            let mut line = payload.to_string();
                            line.push('\n');
                            if stdin.write_all(line.as_bytes()).await.is_err() {
                                break;
                            }
                            let _ = stdin.flush().await;
                        }
                        if send_json(&mut socket, serde_json::json!({"type":"input_ack","seq":in_seq})).await.is_err() {
                            break;
                        }
                    }
                    ViewerMessage::ClipboardGrant { enabled } => {
                        clipboard_enabled = enabled && allow_clipboard;
                        if send_json(&mut socket, serde_json::json!({"type":"clipboard_state","enabled":clipboard_enabled})).await.is_err() {
                            break;
                        }
                    }
                    ViewerMessage::Clipboard { id, operation, text } => {
                        if !clipboard_enabled || !allow_clipboard {
                            if send_json(&mut socket, serde_json::json!({"type":"clipboard_result","id":id,"ok":false})).await.is_err() {
                                break;
                            }
                            continue;
                        }
                        let cmd = match operation {
                            ClipboardOperation::Read => {
                                Some(serde_json::json!({"type":"clipboard_read","id":id}))
                            }
                            ClipboardOperation::Write => {
                                Some(serde_json::json!({"type":"clipboard_write","id":id,"text":text.unwrap_or_default()}))
                            }
                            ClipboardOperation::Cancel => None,
                        };
                        if let Some(cmd) = cmd {
                            let mut line = cmd.to_string();
                            line.push('\n');
                            if stdin.write_all(line.as_bytes()).await.is_err() {
                                break;
                            }
                            let _ = stdin.flush().await;
                        }
                    }
                    ViewerMessage::AudioControl { enabled } => {
                        let state = if enabled { "unavailable" } else { "stopped" };
                        if send_json(&mut socket, serde_json::json!({"type":"audio_status","state":state})).await.is_err() {
                            break;
                        }
                    }
                    ViewerMessage::Stop | ViewerMessage::Start { .. } => break,
                }
            }
            line = lines.next_line() => {
                let Ok(Some(line)) = line else { break };
                let Ok(event) = serde_json::from_str::<HelperEvent>(&line) else { continue };
                match event {
                    HelperEvent::Ready { width, height } => {
                        let ready = serde_json::json!({
                            "type": "ready",
                            "title": "Windows Desktop",
                            "width": width,
                            "height": height,
                            "backend": "win32-gdi",
                            "allowInput": allow_input,
                            "allowClipboard": allow_clipboard,
                            "allowAudio": false,
                            "inputCapabilities": {
                                "pointer": allow_input,
                                "wheel": allow_input,
                                "key": allow_input,
                                "text": allow_input
                            },
                            "extendedInput": false
                        });
                        if send_json(&mut socket, ready).await.is_err() {
                            break;
                        }
                    }
                    HelperEvent::Frame { width, height, capture_ms, encode_ms, data } => {
                        let Ok(jpeg) = STANDARD.decode(data.as_bytes()) else { continue };
                        if jpeg.is_empty() || jpeg.len() > JPEG_BYTES {
                            continue;
                        }
                        seq = seq.saturating_add(1);
                        let info = FrameInfo {
                            seq,
                            width,
                            height,
                            format: "image/jpeg".to_owned(),
                            capture_ms: f64::from(capture_ms),
                            encode_ms: f64::from(encode_ms),
                            timing: Some("measured".to_owned()),
                            source_input_seq: Some(last_input_seq),
                        };
                        if let Ok(packet) = info.packet(&jpeg, options.width)
                            && send_binary(&mut socket, packet).await.is_err()
                        {
                            break;
                        }
                    }
                    HelperEvent::ClipboardResult { id, ok, text } => {
                        let msg = if let Some(text) = text {
                            serde_json::json!({"type":"clipboard_result","id":id,"ok":ok,"text":text})
                        } else {
                            serde_json::json!({"type":"clipboard_result","id":id,"ok":ok})
                        };
                        if send_json(&mut socket, msg).await.is_err() {
                            break;
                        }
                    }
                }
            }
        }
    }

    let _ = stdin.write_all(b"{\"type\":\"stop\"}\n").await;
    let _ = child.kill().await;
    let _ = Instant::now();
}
