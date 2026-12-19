//! Windows native WebView2 (`wry`) host for the ported Electron desktop-assistant screens
//! (`settings.html`, `bubble.html`, `notice.html`, `tools.html`, `panel.html`).
#![cfg(target_os = "windows")]

use crate::windows_assistant::{AssistantError, TITLE_SETTINGS};
use raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use serde_json::{Value, json};
use sodashitsu_management_client::loopback::Loopback;
use std::{
    cell::RefCell,
    ffi::OsStr,
    fs,
    mem::zeroed,
    num::NonZeroIsize,
    os::windows::ffi::OsStrExt,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, S_FALSE, S_OK, WPARAM},
    Graphics::Dwm::DwmExtendFrameIntoClientArea,
    System::{
        Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        LibraryLoader::GetModuleHandleW,
    },
    UI::{
        Controls::MARGINS,
        HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
        Input::KeyboardAndMouse::ReleaseCapture,
        Shell::ShellExecuteW,
        WindowsAndMessaging::{
            CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
            DispatchMessageW, FindWindowW, GetClientRect, GetMessageW, HTCAPTION, IsWindow,
            IsZoomed, MSG, PostMessageW, PostQuitMessage, RegisterClassExW, SPI_GETWORKAREA,
            SW_MINIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWMAXIMIZED, SW_SHOWNORMAL, SendMessageW,
            SetForegroundWindow, ShowWindow, SystemParametersInfoW, TranslateMessage, WM_APP,
            WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_NCLBUTTONDOWN, WM_SIZE, WNDCLASSEXW,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        },
    },
};
use wry::{
    NewWindowResponse, PermissionResponse, Rect as WryRect, WebContext, WebView, WebViewBuilder,
    dpi::{PhysicalPosition, PhysicalSize},
    http::{Response as HttpResponse, header::CONTENT_TYPE},
};

const WM_IPC_EVENT: u32 = WM_APP + 10;

pub const TITLE_BUBBLE: &str = "操舵室 会話";
pub const TITLE_TOOLS: &str = "操舵室 ツール";

pub const CLASS_BUBBLE: &str = "SodashitsuWebView_bubble";
pub const CLASS_SETTINGS: &str = "SodashitsuWebView_settings";
pub const CLASS_TOOLS: &str = "SodashitsuWebView_tools";

#[derive(Debug, Clone, Copy)]
pub struct AnchorRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub fn find_existing_window(class_name: &str) -> Option<HWND> {
    let class_w = wide(class_name);
    let hwnd = unsafe { FindWindowW(class_w.as_ptr(), null()) };
    if hwnd.is_null() { None } else { Some(hwnd) }
}

pub fn focus_existing_window(class_name: &str) -> bool {
    if let Some(hwnd) = find_existing_window(class_name) {
        unsafe {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
        true
    } else {
        false
    }
}

pub fn close_existing_window(class_name: &str) -> bool {
    if let Some(hwnd) = find_existing_window(class_name) {
        unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        true
    } else {
        false
    }
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn asset_lookup(path: &str) -> Option<(&'static str, &'static [u8])> {
    let name = path.trim_start_matches('/');
    Some(match name {
        "settings.html" => (
            "text/html; charset=utf-8",
            include_bytes!("../assets/ui/settings.html"),
        ),
        "bubble.html" => (
            "text/html; charset=utf-8",
            include_bytes!("../assets/ui/bubble.html"),
        ),
        "notice.html" => (
            "text/html; charset=utf-8",
            include_bytes!("../assets/ui/notice.html"),
        ),
        "tools.html" => (
            "text/html; charset=utf-8",
            include_bytes!("../assets/ui/tools.html"),
        ),
        "panel.html" => (
            "text/html; charset=utf-8",
            include_bytes!("../assets/ui/panel.html"),
        ),
        "character.html" => (
            "text/html; charset=utf-8",
            include_bytes!("../assets/ui/character.html"),
        ),
        "style.css" => (
            "text/css; charset=utf-8",
            include_bytes!("../assets/ui/style.css"),
        ),
        "appearance.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/appearance.js"),
        ),
        "settings.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/settings.js"),
        ),
        "bubble.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/bubble.js"),
        ),
        "notice.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/notice.js"),
        ),
        "tools.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/tools.js"),
        ),
        "window.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/window.js"),
        ),
        "sections.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/sections.js"),
        ),
        "apps.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/apps.js"),
        ),
        "reminders.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/reminders.js"),
        ),
        "reminder-notices.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/reminder-notices.js"),
        ),
        "recording.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/recording.js"),
        ),
        "capture.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/capture.js"),
        ),
        "ocr.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/ocr.js"),
        ),
        "file-inputs.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/file-inputs.js"),
        ),
        "resize.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/resize.js"),
        ),
        "tool-window.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/tool-window.js"),
        ),
        "actor.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/actor.js"),
        ),
        "character.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../assets/ui/character.js"),
        ),
        "sodashitsu-icon.svg" => (
            "image/svg+xml",
            include_bytes!("../assets/ui/sodashitsu-icon.svg"),
        ),
        "captain-female.svg" => (
            "image/svg+xml",
            include_bytes!("../assets/ui/captain-female.svg"),
        ),
        "captain-male.svg" => (
            "image/svg+xml",
            include_bytes!("../assets/ui/captain-male.svg"),
        ),
        "captain-robot.svg" => (
            "image/svg+xml",
            include_bytes!("../assets/ui/captain-robot.svg"),
        ),
        "captain-female.png" => ("image/png", include_bytes!("../assets/captain-female.png")),
        "captain-male.png" => ("image/png", include_bytes!("../assets/captain-male.png")),
        "captain-robot.png" => ("image/png", include_bytes!("../assets/captain-robot.png")),
        _ => return None,
    })
}

const BRIDGE_INIT_SCRIPT: &str = r#"
(() => {
  if (window.assistant) return;
  let nextId = 1;
  const pending = new Map();
  const listeners = new Map();
  window.__sodaIpcResolve = (id, ok, value) => {
    const entry = pending.get(id);
    if (!entry) return;
    pending.delete(id);
    if (ok) entry.resolve(value);
    else entry.reject(new Error(typeof value === 'string' ? value : (value?.message || '操作に失敗しました')));
  };
  window.__sodaIpcEvent = (name, payload) => {
    const set = listeners.get(name);
    if (!set) return;
    for (const cb of [...set]) {
      try { cb(payload); } catch {}
    }
  };
  const invoke = (method, params) => new Promise((resolve, reject) => {
    const id = nextId++;
    pending.set(id, { resolve, reject });
    try {
      window.ipc.postMessage(JSON.stringify({ id, method, params: params === undefined ? null : params }));
    } catch (e) {
      pending.delete(id);
      reject(e);
    }
  });
  const on = (name, cb) => {
    let set = listeners.get(name);
    if (!set) { set = new Set(); listeners.set(name, set); }
    set.add(cb);
    return () => { set.delete(cb); };
  };
  const api = {
    read: () => invoke('assistant:read'),
    save: (p) => invoke('assistant:save', p),
    open: () => invoke('assistant:open'),
    settings: () => invoke('assistant:settings'),
    chat: () => invoke('assistant:chat'),
    openTools: () => invoke('assistant:tools-open'),
    hide: () => invoke('assistant:hide'),
    appearanceState: () => invoke('assistant:appearance-state'),
    onAppearance: (cb) => on('assistant:appearance-changed', cb),
    windowState: () => invoke('assistant:window-state'),
    onWindowState: (cb) => on('assistant:window-state-changed', cb),
    windowAction: (a) => invoke('assistant:window-action', a),
    windowResize: (p) => invoke('assistant:window-resize', p),
    characters: () => invoke('assistant:character-list'),
    characterInfo: () => invoke('assistant:character-info'),
    characterActor: () => invoke('assistant:character-actor'),
    characterState: () => invoke('assistant:character-state'),
    onCharacterState: (cb) => on('assistant:character-state-changed', cb),
    displays: () => invoke('assistant:display-list'),
    conversation: () => invoke('assistant:conversation'),
    onConversation: (cb) => on('assistant:conversation-changed', cb),
    startSession: (p) => invoke('assistant:start-session', p),
    stopSession: (p) => invoke('assistant:stop-session', p),
    adoptSession: (p) => invoke('assistant:adopt-session', p),
    sendMessage: (p) => invoke('assistant:send-message', p),
    openSession: (p) => invoke('assistant:open-session', p),
    openAgent: (p) => invoke('assistant:agent-open', p),
    agentModels: (p) => invoke('assistant:agent-models', p),
    chooseCaptain: (p) => invoke('assistant:captain-choice', p),
    inbox: () => invoke('assistant:inbox'),
    onInbox: (cb) => on('assistant:inbox-changed', cb),
    readNotice: (p) => invoke('assistant:read-notice', p),
    openSource: (p) => invoke('assistant:open-source', p),
    replySource: (p) => invoke('assistant:reply-source', p),
    refreshNotificationSummary: (p) => invoke('assistant:notification-summary-refresh', p),
    draftState: () => invoke('assistant:draft-state'),
    consumeDraft: (p) => invoke('assistant:draft-consume', p),
    draftTranscription: (p) => invoke('assistant:transcription-draft', p),
    draftMessage: (p) => invoke('assistant:draft-message', p),
    onDraft: (cb) => on('assistant:draft-changed', cb),
    voiceState: () => invoke('assistant:voice-state'),
    onVoice: (cb) => on('assistant:voice-changed', cb),
    voiceSpeakers: (p) => invoke('assistant:voice-speakers', p),
    voiceVersions: () => invoke('assistant:voice-versions'),
    matchVoice: (p) => invoke('assistant:voice-match', p),
    testVoice: (p) => invoke('assistant:voice-test', p),
    stopVoice: () => invoke('assistant:voice-stop'),
    reminders: () => invoke('assistant:reminders'),
    saveReminder: (p) => invoke('assistant:reminder-save', p),
    removeReminder: (p) => invoke('assistant:reminder-remove', p),
    acknowledgeReminder: (p) => invoke('assistant:reminder-ack', p),
    onReminders: (cb) => on('assistant:reminders-changed', cb),
    apps: () => invoke('assistant:apps'),
    openApp: (p) => invoke('assistant:app-open', p),
    callApp: (p) => invoke('assistant:app-call', p),
    beginRecording: () => invoke('assistant:record-start'),
    stopRecording: (p) => invoke('assistant:record-stop', p),
    discardRecording: (p) => invoke('assistant:record-discard', p),
    transcribeRecording: (p) => invoke('assistant:record-transcribe', p),
    onRecordingCancelled: (cb) => on('assistant:recording-cancelled', cb),
    screenshotSources: () => invoke('assistant:screenshot-sources'),
    approveScreenshot: (p) => invoke('assistant:screenshot-approve', p),
    submitScreenshot: (p) => invoke('assistant:screenshot-submit', p),
    cancelScreenshot: (p) => invoke('assistant:screenshot-cancel', p),
    previewYukkuriCharacters: () => invoke('assistant:yukkuri-characters-preview'),
    previewCharacterPack: () => invoke('assistant:character-pack-preview'),
    importCharacterPack: (p) => invoke('assistant:character-pack-import', p),
    removeCharacterPack: (p) => invoke('assistant:character-pack-remove', p),
  };
  Object.defineProperty(window, 'assistant', { value: Object.freeze(api), configurable: false, writable: false });
  document.addEventListener('mousedown', (ev) => {
    if (ev.button !== 0) return;
    if (document.body && document.body.classList.contains('bubble')) return;
    const header = ev.target && ev.target.closest ? ev.target.closest('.assistant-window-header') : null;
    if (!header) return;
    if (ev.target.closest('button, a, input, select, textarea, [data-window-action]')) return;
    ev.preventDefault();
    invoke('assistant:window-drag').catch(() => {});
  });
})();
"#;

fn preferences_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Sodashitsu").join("assistant-preferences.json")
}

fn default_preferences(server_url: Option<&str>) -> Value {
    json!({
        "enabled": true,
        "mode": "character",
        "appearance": "dark",
        "colorTheme": "sodashitsu-assistant-dark",
        "windowLayer": "front",
        "characterId": "captain-female",
        "characterSize": 220,
        "serverOrigin": server_url.unwrap_or("http://127.0.0.1:7780"),
        "position": null,
        "quietFullscreen": false,
        "remoteNotifications": false,
        "mute": false,
        "voiceEnabled": false,
        "voiceProvider": "system",
        "voiceCoreVersion": "",
        "voicevoxOrigin": "http://127.0.0.1:50021",
        "voicevoxStyleId": 2,
        "voiceFollowCharacter": true,
        "idleFloating": true,
        "iconRotation": true,
        "reducedMotion": false,
        "followSystemMotion": true,
        "allowPluginCharacters": false,
        "allowPluginViews": false,
        "allowPluginActions": false,
        "transcriptionEnabled": false,
        "transcriptionProvider": "agent",
        "transcriptionOrigin": "http://127.0.0.1:8080",
        "ocrEnabled": false,
        "ocrProvider": "agent",
        "ocrExecutable": "",
        "ocrLanguage": "jpn+eng"
    })
}

fn load_preferences(server_url: Option<&str>) -> Value {
    let mut prefs = default_preferences(server_url);
    if let Ok(bytes) = fs::read(preferences_path())
        && let Ok(Value::Object(saved)) = serde_json::from_slice::<Value>(&bytes)
        && let Some(dst) = prefs.as_object_mut()
    {
        for (k, v) in saved {
            dst.insert(k, v);
        }
    }
    if let Some(url) = server_url
        && let Some(dst) = prefs.as_object_mut()
    {
        dst.insert("serverOrigin".into(), Value::String(url.to_owned()));
    }
    prefs
}

fn save_preferences(mut next: Value, server_url: Option<&str>) -> Result<Value, String> {
    let mut merged = load_preferences(server_url);
    if let (Some(dst), Some(src)) = (merged.as_object_mut(), next.as_object_mut()) {
        for (k, v) in src.iter() {
            dst.insert(k.clone(), v.clone());
        }
    }
    let path = preferences_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("設定ディレクトリを作成できません: {e}"))?;
    }
    let bytes = serde_json::to_vec_pretty(&merged).map_err(|e| e.to_string())?;
    fs::write(&path, bytes).map_err(|e| format!("設定を保存できません: {e}"))?;
    Ok(merged)
}

fn primary_display() -> Value {
    let mut work: RECT = unsafe { zeroed() };
    let ok =
        unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut _, 0) };
    let (x, y, w, h) = if ok != 0 {
        (
            work.left,
            work.top,
            work.right - work.left,
            work.bottom - work.top,
        )
    } else {
        (0, 0, 1920, 1040)
    };
    json!([
        {
            "id": "primary",
            "label": format!("プライマリ ({w}x{h})"),
            "workArea": { "x": x, "y": y, "width": w, "height": h }
        }
    ])
}

fn character_info_for(id: &str) -> Value {
    match id {
        "captain-male" => json!({
            "id": "captain-male",
            "name": "男性船長",
            "uri": "captain-male.png",
            "greeting": "こちら男性船長。何か用件があれば話しかけてくれ。"
        }),
        "captain-robot" => json!({
            "id": "captain-robot",
            "name": "ロボット船長",
            "uri": "captain-robot.png",
            "greeting": "ロボット船長、待機中です。ご指示をどうぞ。"
        }),
        "sodashitsu-icon" => json!({
            "id": "sodashitsu-icon",
            "name": "操舵室アイコン",
            "uri": "sodashitsu-icon.svg",
            "greeting": "操舵室アシスタントが待機しています。"
        }),
        _ => json!({
            "id": "captain-female",
            "name": "女性船長",
            "uri": "captain-female.png",
            "greeting": "操舵室アシスタントです。ご用件をどうぞ。"
        }),
    }
}

fn fetch_live_inbox(server_url: Option<&str>) -> Value {
    let Some(url) = server_url else {
        return json!({
            "revision": 1,
            "status": "login",
            "notices": [],
            "noticeSummaries": {},
            "latestNotification": null,
            "agentList": { "agents": [], "total": 0, "working": 0, "blocked": 0 }
        });
    };
    let Ok(endpoint) = Loopback::parse(url) else {
        return json!({
            "revision": 1,
            "status": "offline",
            "notices": [],
            "noticeSummaries": {},
            "latestNotification": null,
            "agentList": { "agents": [], "total": 0, "working": 0, "blocked": 0 }
        });
    };
    let Ok(session) = std::env::var("SODA_SESSION") else {
        return json!({
            "revision": 1,
            "status": "login",
            "notices": [],
            "noticeSummaries": {},
            "latestNotification": null,
            "agentList": { "agents": [], "total": 0, "working": 0, "blocked": 0 }
        });
    };
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return json!({
            "revision": 1,
            "status": "offline",
            "notices": [],
            "noticeSummaries": {},
            "latestNotification": null,
            "agentList": { "agents": [], "total": 0, "working": 0, "blocked": 0 }
        });
    };
    let notices = rt
        .block_on(endpoint.api_get(&session, "/api/v1/extension-notices"))
        .ok()
        .and_then(|res| serde_json::from_slice::<Value>(&res.body).ok())
        .and_then(|v| v.get("notices").and_then(Value::as_array).cloned())
        .unwrap_or_default();
    json!({
        "revision": 1,
        "status": "connected",
        "notices": notices,
        "noticeSummaries": {},
        "latestNotification": null,
        "agentList": { "agents": [], "total": 0, "working": 0, "blocked": 0 }
    })
}

fn handle_ipc(
    hwnd: HWND,
    method: &str,
    params: &Value,
    server_url: Option<&str>,
    window_rev: &mut i64,
) -> Result<Value, String> {
    match method {
        "assistant:read" => Ok(load_preferences(server_url)),
        "assistant:save" => save_preferences(params.clone(), server_url),
        "assistant:appearance-state" => {
            let prefs = load_preferences(server_url);
            let mode = prefs
                .get("appearance")
                .and_then(Value::as_str)
                .unwrap_or("dark");
            let mode = match mode {
                "light" | "dark" | "system" => mode,
                _ => "dark",
            };
            Ok(json!({ "revision": 1, "mode": mode, "vars": {} }))
        }
        "assistant:window-state" => {
            *window_rev += 1;
            let maximized = unsafe { IsZoomed(hwnd) != 0 };
            Ok(json!({ "maximized": maximized, "revision": *window_rev }))
        }
        "assistant:window-action" => {
            let action = params.as_str().unwrap_or("");
            match action {
                "minimize" => unsafe {
                    ShowWindow(hwnd, SW_MINIMIZE);
                },
                "maximize" => unsafe {
                    if IsZoomed(hwnd) != 0 {
                        ShowWindow(hwnd, SW_RESTORE);
                    } else {
                        ShowWindow(hwnd, SW_SHOWMAXIMIZED);
                    }
                },
                "close" => unsafe {
                    PostMessageW(hwnd, WM_CLOSE, 0, 0);
                },
                _ => {}
            }
            *window_rev += 1;
            let maximized = unsafe { IsZoomed(hwnd) != 0 };
            Ok(json!({ "maximized": maximized, "revision": *window_rev }))
        }
        "assistant:window-resize" => Ok(json!({ "token": "native" })),
        "assistant:window-drag" => {
            unsafe {
                ReleaseCapture();
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, 0);
            }
            Ok(json!({ "ok": true }))
        }
        "assistant:hide" => {
            unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
            Ok(json!({ "ok": true }))
        }
        "assistant:open" => {
            let prefs = load_preferences(server_url);
            if let Some(url) =
                server_url.or_else(|| prefs.get("serverOrigin").and_then(Value::as_str))
            {
                let open_w = wide("open");
                let url_w = wide(url);
                unsafe {
                    ShellExecuteW(
                        null_mut(),
                        open_w.as_ptr(),
                        url_w.as_ptr(),
                        null(),
                        null(),
                        SW_SHOWNORMAL,
                    );
                }
            }
            Ok(json!({ "ok": true }))
        }
        "assistant:settings" => {
            if let Ok(exe) = std::env::current_exe() {
                let mut cmd = std::process::Command::new(exe);
                cmd.arg("settings");
                let _ = cmd.spawn();
            }
            Ok(json!({ "ok": true }))
        }
        "assistant:chat" => {
            if let Ok(exe) = std::env::current_exe() {
                let mut cmd = std::process::Command::new(exe);
                cmd.arg("bubble");
                if let Some(url) = server_url {
                    cmd.args(["--url", url]);
                }
                let _ = cmd.spawn();
            }
            Ok(json!({ "ok": true }))
        }
        "assistant:tools-open" => {
            if let Ok(exe) = std::env::current_exe() {
                let mut cmd = std::process::Command::new(exe);
                cmd.arg("tools");
                if let Some(url) = server_url {
                    cmd.args(["--url", url]);
                }
                let _ = cmd.spawn();
            }
            Ok(json!({ "ok": true }))
        }
        "assistant:character-list" => Ok(json!({ "characters": [] })),
        "assistant:character-info" => {
            let prefs = load_preferences(server_url);
            let id = prefs
                .get("characterId")
                .and_then(Value::as_str)
                .unwrap_or("captain-female");
            Ok(character_info_for(id))
        }
        "assistant:display-list" => Ok(primary_display()),
        "assistant:inbox" => Ok(fetch_live_inbox(server_url)),
        "assistant:conversation" => Ok(json!({
            "revision": 1,
            "connected": server_url.is_some(),
            "status": if server_url.is_some() { "idle" } else { "login" },
            "sessions": [],
            "activeSessionId": null,
            "messages": [],
            "kinds": [],
            "models": []
        })),
        "assistant:draft-state" => Ok(json!({ "revision": 1, "text": "", "attachments": [] })),
        "assistant:voice-state" => Ok(json!({
            "revision": 1,
            "speaking": false,
            "provider": "system",
            "status": "idle"
        })),
        "assistant:voice-speakers" => Ok(json!({ "speakers": [] })),
        "assistant:voice-versions" => Ok(json!({ "versions": [] })),
        "assistant:voice-match" => Ok(json!({ "matched": false })),
        "assistant:voice-stop" => Ok(json!({ "ok": true })),
        "assistant:reminders" => Ok(json!({ "revision": 1, "reminders": [], "notices": [] })),
        "assistant:apps" => Ok(json!({ "revision": 1, "apps": [] })),
        "assistant:agent-models" => Ok(json!({ "models": [] })),
        _ => Err(format!("この機能 ({method}) は第2段階で接続予定です")),
    }
}

struct ComGuard {
    initialized: bool,
}

impl ComGuard {
    fn init_sta() -> Result<Self, AssistantError> {
        let hr = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
        if hr == S_OK || hr == S_FALSE {
            Ok(Self { initialized: true })
        } else {
            Err(AssistantError::Failed(
                "could not initialize COM for Windows WebView2".into(),
            ))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.initialized {
            unsafe { CoUninitialize() };
        }
    }
}

struct Win32Window(HWND);

impl HasWindowHandle for Win32Window {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let hwnd = NonZeroIsize::new(self.0 as isize).ok_or(HandleError::Unavailable)?;
        let handle = Win32WindowHandle::new(hwnd);
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) })
    }
}

thread_local! {
    static ACTIVE_WEBVIEW: RefCell<Option<WebView>> = const { RefCell::new(None) };
    static IPC_RX: RefCell<Option<mpsc::Receiver<String>>> = const { RefCell::new(None) };
    static IPC_SERVER_URL: RefCell<Option<String>> = const { RefCell::new(None) };
    static IPC_WINDOW_REV: RefCell<i64> = const { RefCell::new(1) };
}

fn sync_webview_bounds(hwnd: HWND) {
    let mut rect: RECT = unsafe { zeroed() };
    if unsafe { GetClientRect(hwnd, &mut rect) } == 0 {
        return;
    }
    let width = (rect.right - rect.left).max(1) as u32;
    let height = (rect.bottom - rect.top).max(1) as u32;
    ACTIVE_WEBVIEW.with(|cell| {
        if let Some(wv) = cell.borrow().as_ref() {
            let _ = wv.set_bounds(WryRect {
                position: PhysicalPosition::new(0, 0).into(),
                size: PhysicalSize::new(width, height).into(),
            });
        }
    });
}

fn drain_ipc_messages(hwnd: HWND) {
    let messages: Vec<String> = IPC_RX.with(|cell| {
        let mut out = Vec::new();
        if let Some(rx) = cell.borrow().as_ref() {
            while let Ok(msg) = rx.try_recv() {
                out.push(msg);
            }
        }
        out
    });
    let server_url = IPC_SERVER_URL.with(|cell| cell.borrow().clone());
    for raw in messages {
        let Ok(req) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let Some(id) = req.get("id").and_then(Value::as_i64) else {
            continue;
        };
        let Some(method) = req.get("method").and_then(Value::as_str) else {
            continue;
        };
        let params = req.get("params").cloned().unwrap_or(Value::Null);
        let result = IPC_WINDOW_REV.with(|rev_cell| {
            let mut rev = rev_cell.borrow_mut();
            handle_ipc(hwnd, method, &params, server_url.as_deref(), &mut rev)
        });
        let script = match result {
            Ok(val) => {
                let encoded = serde_json::to_string(&val).unwrap_or_else(|_| "null".to_owned());
                format!("window.__sodaIpcResolve({id}, true, {encoded});")
            }
            Err(err) => {
                let encoded =
                    serde_json::to_string(&err).unwrap_or_else(|_| "\"error\"".to_owned());
                format!("window.__sodaIpcResolve({id}, false, {encoded});")
            }
        };
        ACTIVE_WEBVIEW.with(|cell| {
            if let Some(wv) = cell.borrow().as_ref() {
                let _ = wv.evaluate_script(&script);
            }
        });
    }
}

unsafe extern "system" fn webview_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            sync_webview_bounds(hwnd);
            0
        }
        WM_IPC_EVENT => {
            drain_ipc_messages(hwnd);
            0
        }
        WM_CLOSE => unsafe {
            DestroyWindow(hwnd);
            0
        },
        WM_DESTROY => {
            ACTIVE_WEBVIEW.with(|cell| {
                cell.borrow_mut().take();
            });
            IPC_RX.with(|cell| {
                cell.borrow_mut().take();
            });
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn work_area_rect() -> RECT {
    let mut area: RECT = unsafe { zeroed() };
    let ok =
        unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0) };
    if ok != 0 && area.right > area.left && area.bottom > area.top {
        area
    } else {
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        }
    }
}

fn compute_window_rect(
    page: &str,
    req_w: i32,
    req_h: i32,
    anchor: Option<AnchorRect>,
) -> (i32, i32, i32, i32) {
    let area = work_area_rect();
    let area_w = (area.right - area.left).max(320);
    let area_h = (area.bottom - area.top).max(320);
    let w = req_w.min(area_w);
    let h = req_h.min(area_h);
    if page == "bubble.html" {
        let character = anchor.unwrap_or(AnchorRect {
            x: area.right - 240,
            y: area.bottom - 240,
            width: 240,
            height: 240,
        });
        // Match Electron geometry.ts bubbleBounds:
        // tail tip ends 8px above window bottom, retaining a 6px cap gap above the character.
        let panel_bottom = character.y + 8 - 6;
        let x = (character.x + character.width - w).clamp(area.left, area.right - w);
        let y = (panel_bottom - h).clamp(area.top, area.bottom - h);
        (x, y, w, h)
    } else {
        let x = area.left + (area_w - w) / 2;
        let y = area.top + (area_h - h) / 2;
        (x, y, w, h)
    }
}

fn webview_data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Sodashitsu")
        .join("AssistantWebView2")
}

pub fn show_webview_page(
    page: &str,
    class_id: &str,
    title: &str,
    width: i32,
    height: i32,
    topmost: bool,
    server_url: Option<&str>,
    anchor: Option<AnchorRect>,
) -> Result<(), AssistantError> {
    if focus_existing_window(class_id) {
        return Ok(());
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let _com = ComGuard::init_sta()?;
    let class_name = wide(class_id);
    let title_w = wide(title);
    let is_bubble = page == "bubble.html";
    let (win_x, win_y, win_w, win_h) = compute_window_rect(page, width, height, anchor);
    let hwnd = unsafe {
        let hinstance = GetModuleHandleW(null());
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(webview_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: null_mut(),
        };
        let _ = RegisterClassExW(&wc);
        let mut ex_style = 0u32;
        if topmost {
            ex_style |= WS_EX_TOPMOST;
        }
        if is_bubble {
            ex_style |= WS_EX_TOOLWINDOW;
        }
        let hwnd = CreateWindowExW(
            ex_style,
            class_name.as_ptr(),
            title_w.as_ptr(),
            WS_POPUP,
            win_x,
            win_y,
            win_w,
            win_h,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        );
        if hwnd.is_null() {
            return Err(AssistantError::Failed("CreateWindowExW failed".into()));
        }
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        hwnd
    };

    let (tx, rx) = mpsc::channel::<String>();
    IPC_RX.with(|cell| *cell.borrow_mut() = Some(rx));
    IPC_SERVER_URL.with(|cell| *cell.borrow_mut() = server_url.map(ToOwned::to_owned));

    let hwnd_raw = hwnd as usize;
    let mut context = WebContext::new(Some(webview_data_dir()));
    let url = format!("http://sodaui.localhost/{page}");
    let webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_custom_protocol("sodaui".to_owned(), |_id, req| {
            let path = req.uri().path();
            if let Some((mime, bytes)) = asset_lookup(path) {
                HttpResponse::builder()
                    .status(200)
                    .header(CONTENT_TYPE, mime)
                    .body(std::borrow::Cow::Borrowed(bytes))
                    .unwrap()
            } else {
                HttpResponse::builder()
                    .status(404)
                    .header(CONTENT_TYPE, "text/plain; charset=utf-8")
                    .body(std::borrow::Cow::Borrowed(&b"not found"[..]))
                    .unwrap()
            }
        })
        .with_initialization_script(BRIDGE_INIT_SCRIPT)
        .with_ipc_handler(move |req| {
            let _ = tx.send(req.into_body());
            unsafe {
                PostMessageW(hwnd_raw as HWND, WM_IPC_EVENT, 0, 0);
            }
        })
        .with_transparent(true)
        .with_background_color((0, 0, 0, 0))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_permission_handler(|_| PermissionResponse::Deny)
        .with_url(&url)
        .build(&Win32Window(hwnd))
        .map_err(|e| AssistantError::Failed(format!("WebView2 build failed: {e}")))?;

    ACTIVE_WEBVIEW.with(|cell| *cell.borrow_mut() = Some(webview));
    sync_webview_bounds(hwnd);

    unsafe {
        let mut msg: MSG = zeroed();
        loop {
            let res = GetMessageW(&mut msg, null_mut(), 0, 0);
            if res <= 0 {
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
    }
    ACTIVE_WEBVIEW.with(|cell| *cell.borrow_mut() = None);
    Ok(())
}

pub fn show_settings_webview(
    topmost: bool,
    server_url: Option<&str>,
) -> Result<(), AssistantError> {
    show_webview_page(
        "settings.html",
        CLASS_SETTINGS,
        TITLE_SETTINGS,
        520,
        670,
        topmost,
        server_url,
        None,
    )
}

pub fn show_bubble_webview(
    topmost: bool,
    server_url: Option<&str>,
    anchor: Option<AnchorRect>,
) -> Result<(), AssistantError> {
    show_webview_page(
        "bubble.html",
        CLASS_BUBBLE,
        TITLE_BUBBLE,
        400,
        640,
        topmost,
        server_url,
        anchor,
    )
}

pub fn show_tools_webview(topmost: bool, server_url: Option<&str>) -> Result<(), AssistantError> {
    show_webview_page(
        "tools.html",
        CLASS_TOOLS,
        TITLE_TOOLS,
        640,
        760,
        topmost,
        server_url,
        None,
    )
}
