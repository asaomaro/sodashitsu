//! Native Windows desktop share backend using Windows .NET System.Drawing + Win32 user32 input.
use crate::runtime::Shared;
use axum::extract::ws::{Message, WebSocket};
use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::StreamExt;
use serde::Deserialize;
use sodashitsu_protocol::desktop_view::{
    AUDIO_MAX_BYTES, AudioPacket, CLIPBOARD_UTF16, ClipboardOperation, FrameInfo, Input,
    JPEG_BYTES, PointerEvent, ViewerMessage,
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
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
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
[StructLayout(LayoutKind.Sequential)]
public struct WAVEFORMATEX {
    public ushort wFormatTag;
    public ushort nChannels;
    public uint nSamplesPerSec;
    public uint nAvgBytesPerSec;
    public ushort nBlockAlign;
    public ushort wBitsPerSample;
    public ushort cbSize;
}
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]
class MMDeviceEnumeratorComObject {}
[ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceEnumerator {
    int EnumAudioEndpoints(int dataFlow, int dwStateMask, out IntPtr ppDevices);
    int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice ppEndpoint);
}
[ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDevice {
    int Activate(ref Guid iid, int dwClsCtx, IntPtr pActivationParams, [MarshalAs(UnmanagedType.IUnknown)] out object ppInterface);
}
[ComImport, Guid("1CB9AD4C-DBFA-4c32-B178-C2F568A703B2"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioClient {
    int Initialize(int ShareMode, uint StreamFlags, long hnsBufferDuration, long hnsPeriodicity, ref WAVEFORMATEX pFormat, IntPtr AudioSessionGuid);
    int GetBufferSize(out uint pNumBufferFrames);
    int GetStreamLatency(out long phnsLatency);
    int GetCurrentPadding(out uint pNumPaddingFrames);
    int IsFormatSupported(int ShareMode, ref WAVEFORMATEX pFormat, out IntPtr ppClosestMatch);
    int GetMixFormat(out IntPtr ppDeviceFormat);
    int GetDevicePeriod(out long phnsDefaultDevicePeriod, out long phnsMinimumDevicePeriod);
    int Start();
    int Stop();
    int Reset();
    int SetEventHandle(IntPtr eventHandle);
    int GetService(ref Guid riid, [MarshalAs(UnmanagedType.IUnknown)] out object ppv);
}
[ComImport, Guid("C8ADBD64-E71E-48a0-A4DE-185C395CD317"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioCaptureClient {
    int GetBuffer(out IntPtr ppData, out uint pNumFramesToRead, out uint pdwFlags, out ulong pu64DevicePosition, out ulong pu64QPCPosition);
    int ReleaseBuffer(uint NumFramesRead);
    int GetNextPacketSize(out uint pNumFramesInNextPacket);
}
public class SodaWinAudio : IDisposable {
    private IAudioClient client;
    private IAudioCaptureClient capture;
    private bool started;
    public bool Start() {
        try {
            var enumerator = (IMMDeviceEnumerator)new MMDeviceEnumeratorComObject();
            IMMDevice device;
            if (enumerator.GetDefaultAudioEndpoint(0, 1, out device) != 0 || device == null) return false;
            var iidClient = new Guid("1CB9AD4C-DBFA-4c32-B178-C2F568A703B2");
            object obj;
            if (device.Activate(ref iidClient, 23, IntPtr.Zero, out obj) != 0 || obj == null) return false;
            client = (IAudioClient)obj;
            var fmt = new WAVEFORMATEX {
                wFormatTag = 1, nChannels = 2, nSamplesPerSec = 48000,
                wBitsPerSample = 16, nBlockAlign = 4, nAvgBytesPerSec = 48000 * 4, cbSize = 0
            };
            uint flags = 0x00020000u | 0x80000000u | 0x08000000u;
            if (client.Initialize(0, flags, 2000000, 0, ref fmt, IntPtr.Zero) != 0) return false;
            var iidCap = new Guid("C8ADBD64-E71E-48a0-A4DE-185C395CD317");
            object capObj;
            if (client.GetService(ref iidCap, out capObj) != 0 || capObj == null) return false;
            capture = (IAudioCaptureClient)capObj;
            if (client.Start() != 0) return false;
            started = true;
            return true;
        } catch {
            Dispose();
            return false;
        }
    }
    public byte[] ReadChunk(int maxBytes) {
        if (!started || capture == null) return null;
        uint nextFrames;
        if (capture.GetNextPacketSize(out nextFrames) != 0 || nextFrames == 0) return null;
        IntPtr data; uint frames; uint flags; ulong pos, qpc;
        if (capture.GetBuffer(out data, out frames, out flags, out pos, out qpc) != 0) return null;
        try {
            int bytes = (int)frames * 4;
            if (bytes <= 0) return null;
            if (bytes > maxBytes) bytes = maxBytes - (maxBytes % 4);
            byte[] buf = new byte[bytes];
            if ((flags & 0x2u) == 0 && data != IntPtr.Zero) {
                Marshal.Copy(data, buf, 0, bytes);
            }
            return buf;
        } finally {
            capture.ReleaseBuffer(frames);
        }
    }
    public void Dispose() {
        if (started && client != null) { try { client.Stop(); } catch {} }
        started = false; capture = null; client = null;
    }
}
"@
[void][SodaWinInput]::SetProcessDPIAware()
$allScreens = @([System.Windows.Forms.Screen]::AllScreens)
$monitors = @()
$idx = 0
$primaryId = 'DISPLAY1'
foreach ($sc in $allScreens) {
    $idx++
    $rawId = ($sc.DeviceName -replace '^\\\\\.\\', '')
    if ([string]::IsNullOrWhiteSpace($rawId) -or $rawId -eq 'all') { $rawId = "DISPLAY$idx" }
    $b = $sc.Bounds
    $monitors += @{
        id = $rawId
        x = [int]$b.X
        y = [int]$b.Y
        width = [int]$b.Width
        height = [int]$b.Height
        primary = [bool]$sc.Primary
    }
    if ($sc.Primary) { $primaryId = $rawId }
}
$allowMon = ($env:SODA_DS_ALLOW_MONITORS -eq '1')
$reqMon = [string]$env:SODA_DS_MONITOR
$selectedId = $primaryId
$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
if ($allowMon -and -not [string]::IsNullOrWhiteSpace($reqMon)) {
    if ($reqMon -eq 'all' -and $monitors.Count -gt 0) {
        $minX = ($monitors | ForEach-Object { $_.x } | Measure-Object -Minimum).Minimum
        $minY = ($monitors | ForEach-Object { $_.y } | Measure-Object -Minimum).Minimum
        $maxR = ($monitors | ForEach-Object { $_.x + $_.width } | Measure-Object -Maximum).Maximum
        $maxB = ($monitors | ForEach-Object { $_.y + $_.height } | Measure-Object -Maximum).Maximum
        $bounds = New-Object System.Drawing.Rectangle([int]$minX, [int]$minY, [int]($maxR - $minX), [int]($maxB - $minY))
        $selectedId = 'all'
    } else {
        $matched = $monitors | Where-Object { $_.id -eq $reqMon } | Select-Object -First 1
        if ($null -ne $matched) {
            $bounds = New-Object System.Drawing.Rectangle([int]$matched.x, [int]$matched.y, [int]$matched.width, [int]$matched.height)
            $selectedId = [string]$matched.id
        }
    }
}
$screenW = [int]$bounds.Width
$screenH = [int]$bounds.Height
$targetW = [Math]::Min($screenW, [Math]::Max(320, [int]$env:SODA_DS_WIDTH))
$targetH = [Math]::Max(1, [int][Math]::Round($screenH * ($targetW / [double]$screenW)))
if ($targetH -gt 2400) {
    $targetH = 2400
    $targetW = [Math]::Max(1, [int][Math]::Round($screenW * ($targetH / [double]$screenH)))
}
$fps = [Math]::Min(30, [Math]::Max(1, [int]$env:SODA_DS_FPS))
$quality = [long][Math]::Min(90, [Math]::Max(20, [int]$env:SODA_DS_QUALITY))
$intervalMs = [int][Math]::Max(33, [Math]::Round(1000.0 / $fps))
$jpegCodec = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object { $_.MimeType -eq 'image/jpeg' } | Select-Object -First 1
$encParams = New-Object System.Drawing.Imaging.EncoderParameters(1)
$encParams.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter([System.Drawing.Imaging.Encoder]::Quality, $quality)

$readyObj = @{
    type = 'ready'
    width = $targetW
    height = $targetH
    screenW = $screenW
    screenH = $screenH
    selected = $selectedId
    bounds = @{ x = [int]$bounds.X; y = [int]$bounds.Y; width = $screenW; height = $screenH }
    monitors = $monitors
}
$readyJson = $readyObj | ConvertTo-Json -Compress -Depth 5
[Console]::Out.WriteLine($readyJson)
[Console]::Out.Flush()

$readTask = $stdin.ReadLineAsync()
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$nextCapture = 0L
$heldKeys = New-Object System.Collections.Generic.HashSet[int]
$heldButtons = New-Object System.Collections.Generic.HashSet[int]

function Release-WinInput() {
    foreach ($btn in @($heldButtons)) {
        $flag = if ($btn -eq 2) { 0x0010 } elseif ($btn -eq 1) { 0x0040 } else { 0x0004 }
        [SodaWinInput]::mouse_event($flag, 0, 0, 0, [UIntPtr]::Zero)
    }
    $heldButtons.Clear()
    foreach ($entry in @($heldKeys)) {
        $vk = $entry -band 0xFF
        $ext = ($entry -band 0x100) -ne 0
        $flags = 2
        if ($ext) { $flags = $flags -bor 1 }
        [SodaWinInput]::keybd_event([byte]$vk, 0, [uint32]$flags, [UIntPtr]::Zero)
    }
    $heldKeys.Clear()
}

function Invoke-WinInput($msg) {
    $kind = $msg.kind
    if ($kind -eq 'pointer') {
        $x = [int]$bounds.X + [int][Math]::Round([double]$msg.x * ($screenW - 1))
        $y = [int]$bounds.Y + [int][Math]::Round([double]$msg.y * ($screenH - 1))
        [void][SodaWinInput]::SetCursorPos($x, $y)
        $ev = $msg.event
        $btn = [int]$msg.button
        if ($ev -eq 'down') {
            $flag = if ($btn -eq 2) { 0x0008 } elseif ($btn -eq 1) { 0x0020 } else { 0x0002 }
            [void]$heldButtons.Add($btn)
            [SodaWinInput]::mouse_event($flag, 0, 0, 0, [UIntPtr]::Zero)
        } elseif ($ev -eq 'up') {
            $flag = if ($btn -eq 2) { 0x0010 } elseif ($btn -eq 1) { 0x0040 } else { 0x0004 }
            [void]$heldButtons.Remove($btn)
            [SodaWinInput]::mouse_event($flag, 0, 0, 0, [UIntPtr]::Zero)
        }
    } elseif ($kind -eq 'wheel') {
        $delta = [int]$msg.delta
        [SodaWinInput]::mouse_event(0x0800, 0, 0, $delta, [UIntPtr]::Zero)
    } elseif ($kind -eq 'key') {
        $vk = [int]$msg.vk
        if ($vk -gt 0 -and $vk -lt 256) {
            $ext = [bool]$msg.ext
            $flags = if ($msg.down) { 0 } else { 2 }
            if ($ext) { $flags = $flags -bor 1 }
            $entry = $vk -bor ($(if ($ext) { 0x100 } else { 0 }))
            if ($msg.down) { [void]$heldKeys.Add($entry) } else { [void]$heldKeys.Remove($entry) }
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
$audio = $null

try {
    while ($true) {
        while ($readTask.IsCompleted) {
            $line = $readTask.Result
            if ($null -eq $line) { return }
            $readTask = $stdin.ReadLineAsync()
            if ($line.Length -gt 0) {
                try {
                    $cmd = $line | ConvertFrom-Json
                    if ($cmd.type -eq 'stop') { Release-WinInput; return }
                    elseif ($cmd.type -eq 'release') {
                        Release-WinInput
                    } elseif ($cmd.type -eq 'audio_control') {
                        if ($null -ne $audio) { $audio.Dispose(); $audio = $null }
                        if ([bool]$cmd.enabled) {
                            $a = New-Object SodaWinAudio
                            if ($a.Start()) {
                                $audio = $a
                                $resp = @{ type = 'audio_status'; state = 'running' } | ConvertTo-Json -Compress
                            } else {
                                $a.Dispose()
                                $resp = @{ type = 'audio_status'; state = 'unavailable' } | ConvertTo-Json -Compress
                            }
                        } else {
                            $resp = @{ type = 'audio_status'; state = 'stopped' } | ConvertTo-Json -Compress
                        }
                        [Console]::Out.WriteLine($resp)
                        [Console]::Out.Flush()
                    } elseif ($cmd.type -eq 'input') {
                        Invoke-WinInput $cmd.input
                    } elseif ($cmd.type -eq 'clipboard_read') {
                        $txt = ''
                        try { if ([System.Windows.Forms.Clipboard]::ContainsText()) { $txt = [System.Windows.Forms.Clipboard]::GetText() } } catch {}
                        $resp = @{ type = 'clipboard_result'; id = [long]$cmd.id; ok = $true; text = $txt } | ConvertTo-Json -Compress
                        [Console]::Out.WriteLine($resp)
                        [Console]::Out.Flush()
                    } elseif ($cmd.type -eq 'clipboard_write') {
                        $ok = $false
                        try {
                            $txt = [string]$cmd.text
                            if ([string]::IsNullOrEmpty($txt)) {
                                [System.Windows.Forms.Clipboard]::Clear()
                            } else {
                                [System.Windows.Forms.Clipboard]::SetText($txt)
                            }
                            $ok = $true
                        } catch {}
                        $resp = @{ type = 'clipboard_result'; id = [long]$cmd.id; ok = $ok } | ConvertTo-Json -Compress
                        [Console]::Out.WriteLine($resp)
                        [Console]::Out.Flush()
                    }
                } catch {}
            }
        }
        if ($null -ne $audio) {
            for ($ai = 0; $ai -lt 4; $ai++) {
                $achunk = $audio.ReadChunk(7680)
                if ($null -eq $achunk) { break }
                $audioJson = @{ type = 'audio'; data = [Convert]::ToBase64String($achunk) } | ConvertTo-Json -Compress
                [Console]::Out.WriteLine($audioJson)
                [Console]::Out.Flush()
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
            $sleepMs = if ($null -ne $audio) { 8 } else { 15 }
            [System.Threading.Thread]::Sleep([Math]::Min($sleepMs, [int]($nextCapture - $now)))
        }
    }
} finally {
    if ($null -ne $audio) { $audio.Dispose() }
    Release-WinInput
    $dstG.Dispose(); $dstBmp.Dispose(); $srcG.Dispose(); $srcBmp.Dispose()
}
"#;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum HelperEvent {
    Ready {
        width: u16,
        height: u16,
        #[serde(default)]
        selected: Option<String>,
        #[serde(default)]
        bounds: Option<serde_json::Value>,
        #[serde(default)]
        monitors: Option<serde_json::Value>,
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
    AudioStatus {
        state: String,
    },
    Audio {
        data: String,
    },
}

fn dom_code_to_vk(code: &str) -> (u8, bool) {
    if code.len() == 4 && code.starts_with("Key") {
        let ch = code.as_bytes()[3];
        if ch.is_ascii_uppercase() {
            return (ch, false);
        }
    }
    if code.len() == 6 && code.starts_with("Digit") {
        let ch = code.as_bytes()[5];
        if ch.is_ascii_digit() {
            return (ch, false);
        }
    }
    if code.len() == 7 && code.starts_with("Numpad") {
        let ch = code.as_bytes()[6];
        if ch.is_ascii_digit() {
            return (0x60 + (ch - b'0'), false);
        }
    }
    if let Some(num) = code.strip_prefix('F').and_then(|s| s.parse::<u8>().ok())
        && (1..=24).contains(&num)
    {
        return (0x6F + num, false);
    }
    match code {
        "Backspace" => (0x08, false),
        "Tab" => (0x09, false),
        "Enter" => (0x0D, false),
        "NumpadEnter" => (0x0D, true),
        "ShiftLeft" => (0x10, false),
        "ShiftRight" => (0x10, true),
        "ControlLeft" => (0x11, false),
        "ControlRight" => (0x11, true),
        "AltLeft" => (0x12, false),
        "AltRight" => (0x12, true),
        "Pause" => (0x13, false),
        "CapsLock" => (0x14, false),
        "Escape" => (0x1B, false),
        "Space" => (0x20, false),
        "PageUp" => (0x21, true),
        "PageDown" => (0x22, true),
        "End" => (0x23, true),
        "Home" => (0x24, true),
        "ArrowLeft" => (0x25, true),
        "ArrowUp" => (0x26, true),
        "ArrowRight" => (0x27, true),
        "ArrowDown" => (0x28, true),
        "PrintScreen" => (0x2C, true),
        "Insert" => (0x2D, true),
        "Delete" => (0x2E, true),
        "MetaLeft" => (0x5B, true),
        "MetaRight" => (0x5C, true),
        "ContextMenu" => (0x5D, true),
        "NumpadMultiply" => (0x6A, false),
        "NumpadAdd" => (0x6B, false),
        "NumpadSubtract" => (0x6D, false),
        "NumpadDecimal" => (0x6E, false),
        "NumpadDivide" => (0x6F, true),
        "NumLock" => (0x90, true),
        "ScrollLock" => (0x91, false),
        "Semicolon" => (0xBA, false),
        "Equal" => (0xBB, false),
        "Comma" => (0xBC, false),
        "Minus" => (0xBD, false),
        "Period" => (0xBE, false),
        "Slash" => (0xBF, false),
        "Backquote" => (0xC0, false),
        "BracketLeft" => (0xDB, false),
        "Backslash" => (0xDC, false),
        "BracketRight" => (0xDD, false),
        "Quote" => (0xDE, false),
        "IntlRo" => (0xE2, false),
        "IntlYen" => (0xDC, false),
        "Convert" => (0x1C, false),
        "NonConvert" => (0x1D, false),
        "KanaMode" => (0x15, false),
        _ => (0, false),
    }
}

fn supported_dom_codes() -> Vec<String> {
    let mut keys = Vec::with_capacity(110);
    for ch in b'A'..=b'Z' {
        keys.push(format!("Key{}", ch as char));
    }
    for ch in b'0'..=b'9' {
        keys.push(format!("Digit{}", ch as char));
        keys.push(format!("Numpad{}", ch as char));
    }
    for n in 1..=24 {
        keys.push(format!("F{n}"));
    }
    for &name in &[
        "Backspace",
        "Tab",
        "Enter",
        "NumpadEnter",
        "ShiftLeft",
        "ShiftRight",
        "ControlLeft",
        "ControlRight",
        "AltLeft",
        "AltRight",
        "Pause",
        "CapsLock",
        "Escape",
        "Space",
        "PageUp",
        "PageDown",
        "End",
        "Home",
        "ArrowLeft",
        "ArrowUp",
        "ArrowRight",
        "ArrowDown",
        "PrintScreen",
        "Insert",
        "Delete",
        "MetaLeft",
        "MetaRight",
        "ContextMenu",
        "NumpadMultiply",
        "NumpadAdd",
        "NumpadSubtract",
        "NumpadDecimal",
        "NumpadDivide",
        "NumLock",
        "ScrollLock",
        "Semicolon",
        "Equal",
        "Comma",
        "Minus",
        "Period",
        "Slash",
        "Backquote",
        "BracketLeft",
        "Backslash",
        "BracketRight",
        "Quote",
        "IntlRo",
        "IntlYen",
        "Convert",
        "NonConvert",
        "KanaMode",
    ] {
        keys.push(name.to_owned());
    }
    keys
}

async fn write_helper_line(stdin: &mut tokio::process::ChildStdin, line: &str) -> Result<(), ()> {
    tokio::time::timeout(Duration::from_secs(2), async {
        stdin.write_all(line.as_bytes()).await.map_err(|_| ())?;
        stdin.flush().await.map_err(|_| ())
    })
    .await
    .map_err(|_| ())?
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
    let availability_rx = shared.desktop_settings.observe_availability();
    let generation_rx = shared.desktop_settings.observe_source_generation();
    let initial_generation = generation_rx.borrow().0;
    let snapshot = settings_rx.borrow().clone();
    if !*availability_rx.borrow() || !snapshot.policy.enabled || grant.check().is_err() {
        let _ = send_json(
            &mut socket,
            serde_json::json!({"type":"error","message":"接続先のデスクトップ共有は利用できないか使用中です"}),
        )
        .await;
        return;
    }
    let initial_policy = snapshot.policy.clone();
    let allow_input = snapshot.policy.allow_input;
    let allow_clipboard = snapshot.policy.allow_clipboard;
    let allow_monitors = snapshot.policy.allow_monitors;
    let allow_audio = snapshot.policy.allow_audio || snapshot.policy.allow_system_audio;

    let encoded_boot = {
        const BOOT: &str = "$stdin = New-Object System.IO.StreamReader([Console]::OpenStandardInput(), [System.Text.Encoding]::UTF8); $script = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($stdin.ReadLine())); Invoke-Expression $script";
        let utf16: Vec<u8> = BOOT
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        STANDARD.encode(utf16)
    };
    let mut script_line = STANDARD.encode(HELPER_SCRIPT.as_bytes());
    script_line.push('\n');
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
            for entry in [
                "SODA_DS_WIDTH/w",
                "SODA_DS_FPS/w",
                "SODA_DS_QUALITY/w",
                "SODA_DS_ALLOW_MONITORS/w",
                "SODA_DS_MONITOR/w",
            ] {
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
            &encoded_boot,
        ])
        .env("SODA_DS_WIDTH", options.width.to_string())
        .env("SODA_DS_FPS", options.fps.to_string())
        .env("SODA_DS_QUALITY", options.quality.to_string())
        .env(
            "SODA_DS_ALLOW_MONITORS",
            if allow_monitors { "1" } else { "0" },
        )
        .env(
            "SODA_DS_MONITOR",
            options.monitor.as_deref().unwrap_or_default(),
        )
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
    if write_helper_line(&mut stdin, &script_line).await.is_err() {
        let _ = child.kill().await;
        return;
    }
    let stdout = match child.stdout.take() {
        Some(s) => s,
        None => return,
    };
    let mut lines = BufReader::new(stdout).lines();

    let mut seq = 0u64;
    let mut last_input_seq = 0u64;
    let mut control_enabled = false;
    let mut clipboard_enabled = false;
    let mut audio_enabled = false;
    let mut audio_generation = 0u32;
    let mut audio_seq = 0u32;
    let started_at = Instant::now();
    let mut in_flight = false;
    let mut pending_frame: Option<Vec<u8>> = None;
    let mut tick = tokio::time::interval(Duration::from_millis(500));

    loop {
        tokio::select! {
            _ = tick.tick() => {
                let current_policy = settings_rx.borrow().policy.clone();
                if grant.check().is_err()
                    || !*availability_rx.borrow()
                    || generation_rx.borrow().0 != initial_generation
                    || !current_policy.enabled
                    || current_policy != initial_policy
                {
                    break;
                }
            }
            next = socket.next() => {
                let Some(Ok(Message::Text(text))) = next else { break };
                let Ok(input) = ViewerMessage::parse(text.as_bytes()) else { break };
                match input {
                    ViewerMessage::Ack { .. } => {
                        if let Some(packet) = pending_frame.take() {
                            if send_binary(&mut socket, packet).await.is_err() {
                                break;
                            }
                            in_flight = true;
                        } else {
                            in_flight = false;
                        }
                    }
                    ViewerMessage::Control { enabled } => {
                        let next_enabled = enabled && allow_input;
                        if control_enabled && !next_enabled {
                            let _ = write_helper_line(&mut stdin, "{\"type\":\"release\"}\n").await;
                        }
                        control_enabled = next_enabled;
                        if send_json(&mut socket, serde_json::json!({"type":"control","enabled":control_enabled})).await.is_err() {
                            break;
                        }
                    }
                    ViewerMessage::Release => {
                        if control_enabled {
                            let _ = write_helper_line(&mut stdin, "{\"type\":\"release\"}\n").await;
                        }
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
                                    let (vk, ext) = dom_code_to_vk(&code);
                                    serde_json::json!({"type":"input","input":{"kind":"key","vk":vk,"ext":ext,"down":down}})
                                }
                                Input::Text { text } => {
                                    serde_json::json!({"type":"input","input":{"kind":"text","text":text}})
                                }
                            };
                            let mut line = payload.to_string();
                            line.push('\n');
                            if write_helper_line(&mut stdin, &line).await.is_err() {
                                break;
                            }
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
                        if !clipboard_enabled
                            || !allow_clipboard
                            || (matches!(operation, ClipboardOperation::Write) && !allow_input)
                        {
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
                            if write_helper_line(&mut stdin, &line).await.is_err() {
                                break;
                            }
                        }
                    }
                    ViewerMessage::AudioControl { enabled } => {
                        if enabled && !allow_audio {
                            if send_json(&mut socket, serde_json::json!({"type":"audio_status","state":"unavailable"})).await.is_err() {
                                break;
                            }
                            continue;
                        }
                        audio_enabled = enabled;
                        if enabled {
                            audio_generation = audio_generation.saturating_add(1).max(1);
                            audio_seq = 0;
                        }
                        let mut line = serde_json::json!({"type":"audio_control","enabled":enabled}).to_string();
                        line.push('\n');
                        if write_helper_line(&mut stdin, &line).await.is_err() {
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
                    HelperEvent::Ready {
                        width,
                        height,
                        selected,
                        bounds,
                        monitors,
                    } => {
                        let mut ready = serde_json::json!({
                            "type": "ready",
                            "title": "Windows Desktop",
                            "width": width,
                            "height": height,
                            "backend": "windows-gdi",
                            "allowInput": allow_input,
                            "allowClipboard": allow_clipboard,
                            "allowAudio": allow_audio,
                            "inputCapabilities": {
                                "keys": if allow_input { supported_dom_codes() } else { Vec::new() },
                                "text": allow_input,
                                "pointerButtons": if allow_input { vec![0u8, 1, 2] } else { Vec::new() },
                                "wheel": allow_input
                            },
                            "extendedInput": false
                        });
                        if allow_monitors
                            && let (Some(selected), Some(bounds), Some(monitors_val)) =
                                (selected, bounds, monitors)
                        {
                            let list = match monitors_val {
                                serde_json::Value::Array(arr) => arr,
                                single @ serde_json::Value::Object(_) => vec![single],
                                _ => Vec::new(),
                            };
                            if !list.is_empty()
                                && let Some(obj) = ready.as_object_mut()
                            {
                                obj.insert(
                                    "monitorLayout".to_owned(),
                                    serde_json::json!({
                                        "selected": selected,
                                        "bounds": bounds,
                                        "allSupported": true,
                                        "monitors": list,
                                    }),
                                );
                            }
                        }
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
                        if let Ok(packet) = info.packet(&jpeg, options.width) {
                            if in_flight {
                                pending_frame = Some(packet);
                            } else {
                                if send_binary(&mut socket, packet).await.is_err() {
                                    break;
                                }
                                in_flight = true;
                            }
                        }
                    }
                    HelperEvent::ClipboardResult { id, ok, text } => {
                        let msg = if ok {
                            match text {
                                Some(text) if text.encode_utf16().count() <= CLIPBOARD_UTF16 => {
                                    serde_json::json!({"type":"clipboard_result","id":id,"ok":true,"text":text})
                                }
                                Some(_) => {
                                    serde_json::json!({"type":"clipboard_result","id":id,"ok":false})
                                }
                                None => {
                                    serde_json::json!({"type":"clipboard_result","id":id,"ok":true})
                                }
                            }
                        } else {
                            serde_json::json!({"type":"clipboard_result","id":id,"ok":false})
                        };
                        if send_json(&mut socket, msg).await.is_err() {
                            break;
                        }
                    }
                    HelperEvent::AudioStatus { state } => {
                        if state != "running" {
                            audio_enabled = false;
                        }
                        if send_json(&mut socket, serde_json::json!({"type":"audio_status","state":state})).await.is_err() {
                            break;
                        }
                    }
                    HelperEvent::Audio { data } => {
                        if !audio_enabled || !allow_audio || audio_generation == 0 {
                            continue;
                        }
                        let Ok(pcm) = STANDARD.decode(data.as_bytes()) else {
                            continue;
                        };
                        if pcm.is_empty() || pcm.len() > AUDIO_MAX_BYTES || pcm.len() % 4 != 0 {
                            continue;
                        }
                        audio_seq = audio_seq.saturating_add(1).max(1);
                        let ts_ms = started_at.elapsed().as_millis() as u64;
                        if let Ok(packet) = AudioPacket::encode(audio_generation, audio_seq, ts_ms, &pcm)
                            && send_binary(&mut socket, packet).await.is_err()
                        {
                            break;
                        }
                    }
                }
            }
        }
    }

    let _ = write_helper_line(&mut stdin, "{\"type\":\"stop\"}\n").await;
    let _ = child.kill().await;
    let _ = Instant::now();
}
