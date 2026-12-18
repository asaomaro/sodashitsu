//! Windows 11 native desktop assistant windows & settings (`T10.01.windows`).
//!
//! Provides native Win32 top-level windows for `portrait`, `notices`, `conversation`, and
//! `settings` alongside schema-1 fail-closed settings persistence and authenticated loopback
//! HTTP queries to `soda serve`.

use serde::{Deserialize, Serialize};
use sodashitsu_management_client::loopback::{HttpError, Loopback, validate_session};
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};
use uuid::Uuid;

pub const TITLE_PORTRAIT: &str = "操舵室の立ち絵";
pub const TITLE_NOTICES: &str = "操舵室の待機通知";
pub const TITLE_TERMINAL: &str = "操舵室の端末";
pub const TITLE_CONVERSATION: &str = "操舵室の会話";
pub const TITLE_SETTINGS: &str = "操舵室の設定";

const MAX_SETTINGS_BYTES: usize = 8 * 1024;
const MAX_CHARACTER_BYTES: usize = 64;

pub const USAGE: &str = "Usage: soda-desktop-assistant-win --help\n\
       soda-desktop-assistant-win portrait [--character ID] [--always-on-top]\n\
       soda-desktop-assistant-win notices --url http://IP:PORT --workspace UUID\n\
       soda-desktop-assistant-win terminal --url http://IP:PORT --workspace UUID --pane UUID --run UUID\n\
       soda-desktop-assistant-win conversation --url http://IP:PORT --workspace UUID --pane UUID --run UUID\n\
       soda-desktop-assistant-win settings [--config PATH] [--theme system|light|dark] [--window-layer normal|always_on_top] [--tray-enabled true|false] [--save]\n\
Use SODA_SESSION for notices, terminal and conversation.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssistantError {
    Input(&'static str),
    Unauthorized(&'static str),
    Failed(String),
}

impl AssistantError {
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Input(_) => 2,
            Self::Unauthorized(_) => 3,
            Self::Failed(_) => 1,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Input(_) => "invalid_input",
            Self::Unauthorized(_) => "unauthorized",
            Self::Failed(_) => "assistant_failed",
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Input(m) | Self::Unauthorized(m) => m,
            Self::Failed(m) => m,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopSettings {
    pub schema: u8,
    pub theme: String,
    pub window_layer: String,
    pub tray_enabled: bool,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            schema: 1,
            theme: "system".into(),
            window_layer: "normal".into(),
            tray_enabled: false,
        }
    }
}

impl DesktopSettings {
    pub fn validate(&self) -> Result<(), AssistantError> {
        if self.schema != 1 {
            return Err(AssistantError::Failed(format!(
                "unsupported settings schema version: {}",
                self.schema
            )));
        }
        if !matches!(self.theme.as_str(), "system" | "light" | "dark") {
            return Err(AssistantError::Failed(format!(
                "invalid theme value: {}",
                self.theme
            )));
        }
        if !matches!(self.window_layer.as_str(), "normal" | "always_on_top") {
            return Err(AssistantError::Failed(format!(
                "invalid window_layer value: {}",
                self.window_layer
            )));
        }
        Ok(())
    }
}

pub fn default_settings_path() -> Result<PathBuf, AssistantError> {
    #[cfg(target_os = "windows")]
    {
        if let Some(dir) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            return Ok(PathBuf::from(dir).join("sodashitsu").join("desktop.json"));
        }
        if let Some(home) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
            return Ok(PathBuf::from(home).join(".sodashitsu").join("desktop.json"));
        }
        Err(AssistantError::Failed(
            "could not determine Windows settings directory".into(),
        ))
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
            return Ok(PathBuf::from(dir).join("sodashitsu").join("desktop.json"));
        }
        if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
            return Ok(PathBuf::from(home)
                .join(".config")
                .join("sodashitsu")
                .join("desktop.json"));
        }
        Err(AssistantError::Failed(
            "could not determine settings directory".into(),
        ))
    }
}

pub fn load_settings(path: &Path) -> Result<DesktopSettings, AssistantError> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(DesktopSettings::default()),
        Err(err) => {
            return Err(AssistantError::Failed(format!(
                "cannot inspect settings file: {err}"
            )));
        }
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(AssistantError::Failed(
            "settings path must be a regular file (not a symlink)".into(),
        ));
    }
    if meta.len() > MAX_SETTINGS_BYTES as u64 {
        return Err(AssistantError::Failed(
            "settings file exceeds 8 KiB limit".into(),
        ));
    }
    let file = fs::File::open(path)
        .map_err(|e| AssistantError::Failed(format!("failed opening settings file: {e}")))?;
    let mut bytes = Vec::new();
    file.take(MAX_SETTINGS_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| AssistantError::Failed(format!("failed reading settings file: {e}")))?;
    if bytes.len() > MAX_SETTINGS_BYTES {
        return Err(AssistantError::Failed(
            "settings file exceeds 8 KiB limit".into(),
        ));
    }
    let parsed: DesktopSettings = serde_json::from_slice(&bytes)
        .map_err(|e| AssistantError::Failed(format!("invalid settings JSON: {e}")))?;
    parsed.validate()?;
    Ok(parsed)
}

pub fn save_settings(
    path: &Path,
    settings: &DesktopSettings,
    create_parent_if_missing: bool,
) -> Result<(), AssistantError> {
    settings.validate()?;
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    match fs::symlink_metadata(parent) {
        Ok(m) => {
            if m.file_type().is_symlink() || !m.is_dir() {
                return Err(AssistantError::Failed(
                    "settings parent must be a real directory (not a symlink)".into(),
                ));
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound && create_parent_if_missing => {
            fs::create_dir_all(parent).map_err(|e| {
                AssistantError::Failed(format!("failed creating settings directory: {e}"))
            })?;
        }
        Err(_) => {
            return Err(AssistantError::Failed(
                "settings parent directory does not exist".into(),
            ));
        }
    }
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() || !m.is_file() => {
            return Err(AssistantError::Failed(
                "refusing to overwrite symlink or non-file settings path".into(),
            ));
        }
        Ok(_) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(AssistantError::Failed(format!(
                "cannot inspect settings target: {err}"
            )));
        }
    }

    let bytes = serde_json::to_vec_pretty(settings)
        .map_err(|e| AssistantError::Failed(format!("failed serializing settings: {e}")))?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_name = format!(".desktop-settings-{}-{nanos}.tmp", std::process::id());
    let tmp_path = parent.join(tmp_name);
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts
        .open(&tmp_path)
        .map_err(|e| AssistantError::Failed(format!("failed creating temp settings file: {e}")))?;
    if let Err(e) = file
        .write_all(&bytes)
        .and_then(|_| file.write_all(b"\n"))
        .and_then(|_| file.sync_all())
    {
        let _ = fs::remove_file(&tmp_path);
        return Err(AssistantError::Failed(format!(
            "failed writing temp settings file: {e}"
        )));
    }
    drop(file);
    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(AssistantError::Failed(format!(
            "failed committing settings file: {e}"
        )));
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliCommand {
    Help,
    Portrait {
        character: String,
        always_on_top: bool,
    },
    Notices {
        url: String,
        workspace: Uuid,
    },
    Terminal {
        url: String,
        workspace: Uuid,
        pane: Uuid,
        run: Uuid,
    },
    Conversation {
        url: String,
        workspace: Uuid,
        pane: Uuid,
        run: Uuid,
    },
    Settings {
        config: Option<PathBuf>,
        theme: Option<String>,
        window_layer: Option<String>,
        tray_enabled: Option<bool>,
        save: bool,
    },
}

pub fn parse_args(args: &[String]) -> Result<CliCommand, AssistantError> {
    let Some((cmd, rest)) = args.split_first() else {
        return Err(AssistantError::Input(USAGE));
    };
    match cmd.as_str() {
        "--help" | "-h" => {
            if rest.is_empty() {
                Ok(CliCommand::Help)
            } else {
                Err(AssistantError::Input("unexpected arguments after --help"))
            }
        }
        "portrait" => {
            let mut character = "default".to_string();
            let mut always_on_top = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--help" | "-h" => return Ok(CliCommand::Help),
                    "--always-on-top" => {
                        always_on_top = true;
                        i += 1;
                    }
                    "--character" => {
                        let Some(val) = rest.get(i + 1) else {
                            return Err(AssistantError::Input("missing value for --character"));
                        };
                        if val.trim().is_empty()
                            || val.len() > MAX_CHARACTER_BYTES
                            || val.chars().any(char::is_control)
                        {
                            return Err(AssistantError::Input("invalid --character value"));
                        }
                        character = val.clone();
                        i += 2;
                    }
                    _ => return Err(AssistantError::Input("unknown flag for portrait")),
                }
            }
            Ok(CliCommand::Portrait {
                character,
                always_on_top,
            })
        }
        "notices" => {
            let mut url: Option<String> = None;
            let mut workspace: Option<Uuid> = None;
            let mut i = 0;
            while i < rest.len() {
                let flag = rest[i].as_str();
                if flag == "--help" || flag == "-h" {
                    return Ok(CliCommand::Help);
                }
                let Some(val) = rest.get(i + 1) else {
                    return Err(AssistantError::Input("missing value for flag"));
                };
                match flag {
                    "--url" => {
                        let _ = Loopback::parse(val).map_err(|_| {
                            AssistantError::Input("expected a numeric HTTP loopback URL")
                        })?;
                        url = Some(val.clone());
                    }
                    "--workspace" => {
                        workspace = Some(
                            Uuid::parse_str(val)
                                .map_err(|_| AssistantError::Input("invalid --workspace UUID"))?,
                        );
                    }
                    _ => return Err(AssistantError::Input("unknown flag for notices")),
                }
                i += 2;
            }
            Ok(CliCommand::Notices {
                url: url.ok_or(AssistantError::Input("--url is required"))?,
                workspace: workspace.ok_or(AssistantError::Input("--workspace is required"))?,
            })
        }
        "terminal" => {
            let mut url: Option<String> = None;
            let mut workspace: Option<Uuid> = None;
            let mut pane: Option<Uuid> = None;
            let mut run: Option<Uuid> = None;
            let mut i = 0;
            while i < rest.len() {
                let flag = rest[i].as_str();
                if flag == "--help" || flag == "-h" {
                    return Ok(CliCommand::Help);
                }
                let Some(val) = rest.get(i + 1) else {
                    return Err(AssistantError::Input("missing value for flag"));
                };
                match flag {
                    "--url" => {
                        let _ = Loopback::parse(val).map_err(|_| {
                            AssistantError::Input("expected a numeric HTTP loopback URL")
                        })?;
                        url = Some(val.clone());
                    }
                    "--workspace" => {
                        workspace = Some(
                            Uuid::parse_str(val)
                                .map_err(|_| AssistantError::Input("invalid --workspace UUID"))?,
                        );
                    }
                    "--pane" => {
                        pane = Some(
                            Uuid::parse_str(val)
                                .map_err(|_| AssistantError::Input("invalid --pane UUID"))?,
                        );
                    }
                    "--run" => {
                        run = Some(
                            Uuid::parse_str(val)
                                .map_err(|_| AssistantError::Input("invalid --run UUID"))?,
                        );
                    }
                    _ => return Err(AssistantError::Input("unknown flag for terminal")),
                }
                i += 2;
            }
            Ok(CliCommand::Terminal {
                url: url.ok_or(AssistantError::Input("--url is required"))?,
                workspace: workspace.ok_or(AssistantError::Input("--workspace is required"))?,
                pane: pane.ok_or(AssistantError::Input("--pane is required"))?,
                run: run.ok_or(AssistantError::Input("--run is required"))?,
            })
        }
        "conversation" => {
            let mut url: Option<String> = None;
            let mut workspace: Option<Uuid> = None;
            let mut pane: Option<Uuid> = None;
            let mut run: Option<Uuid> = None;
            let mut i = 0;
            while i < rest.len() {
                let flag = rest[i].as_str();
                if flag == "--help" || flag == "-h" {
                    return Ok(CliCommand::Help);
                }
                let Some(val) = rest.get(i + 1) else {
                    return Err(AssistantError::Input("missing value for flag"));
                };
                match flag {
                    "--url" => {
                        let _ = Loopback::parse(val).map_err(|_| {
                            AssistantError::Input("expected a numeric HTTP loopback URL")
                        })?;
                        url = Some(val.clone());
                    }
                    "--workspace" => {
                        workspace = Some(
                            Uuid::parse_str(val)
                                .map_err(|_| AssistantError::Input("invalid --workspace UUID"))?,
                        );
                    }
                    "--pane" => {
                        pane = Some(
                            Uuid::parse_str(val)
                                .map_err(|_| AssistantError::Input("invalid --pane UUID"))?,
                        );
                    }
                    "--run" => {
                        run = Some(
                            Uuid::parse_str(val)
                                .map_err(|_| AssistantError::Input("invalid --run UUID"))?,
                        );
                    }
                    _ => return Err(AssistantError::Input("unknown flag for conversation")),
                }
                i += 2;
            }
            Ok(CliCommand::Conversation {
                url: url.ok_or(AssistantError::Input("--url is required"))?,
                workspace: workspace.ok_or(AssistantError::Input("--workspace is required"))?,
                pane: pane.ok_or(AssistantError::Input("--pane is required"))?,
                run: run.ok_or(AssistantError::Input("--run is required"))?,
            })
        }
        "settings" => {
            let mut config: Option<PathBuf> = None;
            let mut theme: Option<String> = None;
            let mut window_layer: Option<String> = None;
            let mut tray_enabled: Option<bool> = None;
            let mut save = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--help" | "-h" => return Ok(CliCommand::Help),
                    "--save" => {
                        save = true;
                        i += 1;
                    }
                    "--config" => {
                        let Some(val) = rest.get(i + 1) else {
                            return Err(AssistantError::Input("missing value for --config"));
                        };
                        if val.trim().is_empty() || val.contains('\0') {
                            return Err(AssistantError::Input("invalid --config path"));
                        }
                        config = Some(PathBuf::from(val));
                        i += 2;
                    }
                    "--theme" => {
                        let Some(val) = rest.get(i + 1) else {
                            return Err(AssistantError::Input("missing value for --theme"));
                        };
                        if !matches!(val.as_str(), "system" | "light" | "dark") {
                            return Err(AssistantError::Input(
                                "--theme must be system, light, or dark",
                            ));
                        }
                        theme = Some(val.clone());
                        i += 2;
                    }
                    "--window-layer" => {
                        let Some(val) = rest.get(i + 1) else {
                            return Err(AssistantError::Input("missing value for --window-layer"));
                        };
                        if !matches!(val.as_str(), "normal" | "always_on_top") {
                            return Err(AssistantError::Input(
                                "--window-layer must be normal or always_on_top",
                            ));
                        }
                        window_layer = Some(val.clone());
                        i += 2;
                    }
                    "--tray-enabled" => {
                        let Some(val) = rest.get(i + 1) else {
                            return Err(AssistantError::Input("missing value for --tray-enabled"));
                        };
                        let parsed = match val.as_str() {
                            "true" => true,
                            "false" => false,
                            _ => {
                                return Err(AssistantError::Input(
                                    "--tray-enabled must be true or false",
                                ));
                            }
                        };
                        tray_enabled = Some(parsed);
                        i += 2;
                    }
                    _ => return Err(AssistantError::Input("unknown flag for settings")),
                }
            }
            Ok(CliCommand::Settings {
                config,
                theme,
                window_layer,
                tray_enabled,
                save,
            })
        }
        _ => Err(AssistantError::Input(
            "unknown subcommand (expected portrait, notices, terminal, conversation, or settings)",
        )),
    }
}

fn read_session_env() -> Result<String, AssistantError> {
    let raw = std::env::var("SODA_SESSION")
        .map_err(|_| AssistantError::Input("SODA_SESSION is required"))?;
    validate_session(&raw).map_err(|_| AssistantError::Input("invalid SODA_SESSION format"))?;
    Ok(raw)
}

fn map_api_error(err: HttpError) -> AssistantError {
    match err {
        HttpError::Unauthorized => AssistantError::Unauthorized("session rejected by server"),
        HttpError::Rejected(code) if code == 401 || code == 403 => {
            AssistantError::Unauthorized("session rejected by server")
        }
        other => AssistantError::Failed(format!("server API error: {other:?}")),
    }
}

#[cfg(target_os = "windows")]
mod win_gui {
    use super::*;
    use std::cell::RefCell;
    use std::ffi::OsStr;
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, COLOR_WINDOW, DT_LEFT, DT_WORDBREAK, DrawTextW, EndPaint, HBRUSH, PAINTSTRUCT,
        UpdateWindow,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
        GetClientRect, GetMessageW, IDC_ARROW, LoadCursorW, MSG, PostQuitMessage, RegisterClassW,
        SW_SHOW, ShowWindow, TranslateMessage, WM_CLOSE, WM_DESTROY, WM_PAINT, WNDCLASSW,
        WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW,
    };

    thread_local! {
        static BODY_WIDE: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_PAINT => unsafe {
                let mut ps: PAINTSTRUCT = zeroed();
                let hdc = BeginPaint(hwnd, &mut ps);
                if !hdc.is_null() {
                    let mut rect: RECT = zeroed();
                    GetClientRect(hwnd, &mut rect);
                    rect.left += 16;
                    rect.top += 16;
                    rect.right = (rect.right - 16).max(rect.left);
                    rect.bottom = (rect.bottom - 16).max(rect.top);
                    BODY_WIDE.with(|cell| {
                        let text = cell.borrow();
                        if !text.is_empty() {
                            DrawTextW(
                                hdc,
                                text.as_ptr(),
                                (text.len().saturating_sub(1)) as i32,
                                &mut rect,
                                DT_LEFT | DT_WORDBREAK,
                            );
                        }
                    });
                    EndPaint(hwnd, &ps);
                }
                0
            },
            WM_CLOSE => unsafe {
                DestroyWindow(hwnd);
                0
            },
            WM_DESTROY => unsafe {
                PostQuitMessage(0);
                0
            },
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    pub fn show_window(title: &str, body: &str, topmost: bool) -> Result<(), AssistantError> {
        BODY_WIDE.with(|cell| {
            *cell.borrow_mut() = to_wide(body);
        });
        let class_name = to_wide(&format!("SodaDesktopWin_{}", std::process::id()));
        let title_wide = to_wide(title);
        unsafe {
            let hinstance = GetModuleHandleW(null());
            let mut wc: WNDCLASSW = zeroed();
            wc.lpfnWndProc = Some(wnd_proc);
            wc.hInstance = hinstance;
            wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            wc.hbrBackground = (COLOR_WINDOW + 1) as usize as HBRUSH;
            wc.lpszClassName = class_name.as_ptr();
            if RegisterClassW(&wc) == 0 {
                return Err(AssistantError::Failed("RegisterClassW failed".into()));
            }
            let ex_style = if topmost { WS_EX_TOPMOST } else { 0 };
            let hwnd = CreateWindowExW(
                ex_style,
                class_name.as_ptr(),
                title_wide.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                520,
                320,
                null_mut(),
                null_mut(),
                hinstance,
                null(),
            );
            if hwnd.is_null() {
                return Err(AssistantError::Failed("CreateWindowExW failed".into()));
            }
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);

            let mut msg: MSG = zeroed();
            let _ = size_of::<MSG>();
            loop {
                let res = GetMessageW(&mut msg, null_mut(), 0, 0);
                if res <= 0 {
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod win_gui {
    use super::*;
    use objc2::rc::Retained;
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSEventMask,
        NSFloatingWindowLevel, NSTextField, NSWindow, NSWindowStyleMask,
    };
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_foundation::{MainThreadMarker, NSDate, NSDefaultRunLoopMode, NSString};
    use std::sync::atomic::{AtomicBool, Ordering};

    static STOP_REQUESTED: AtomicBool = AtomicBool::new(false);

    unsafe extern "C" {
        fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
    }

    extern "C" fn handle_stop_signal(_: i32) {
        STOP_REQUESTED.store(true, Ordering::Release);
    }

    fn install_signal_handlers() {
        const SIGINT: i32 = 2;
        const SIGTERM: i32 = 15;
        // SAFETY: `handle_stop_signal` only performs an async-signal-safe atomic store.
        unsafe {
            signal(SIGINT, handle_stop_signal);
            signal(SIGTERM, handle_stop_signal);
        }
    }

    pub fn show_window(title: &str, body: &str, topmost: bool) -> Result<(), AssistantError> {
        STOP_REQUESTED.store(false, Ordering::Release);
        install_signal_handlers();

        let mtm = MainThreadMarker::new().ok_or_else(|| {
            AssistantError::Failed("macOS native window must run on the main thread".into())
        })?;
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);

        let rect = CGRect::new(CGPoint::new(140.0, 140.0), CGSize::new(520.0, 340.0));
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable;
        // SAFETY: Standard AppKit window creation on the main thread;
        // `setReleasedWhenClosed(false)` keeps ownership safely under `Retained<NSWindow>`.
        let window: Retained<NSWindow> = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc::<NSWindow>(),
                rect,
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe {
            window.setReleasedWhenClosed(false);
        }
        window.setTitle(&NSString::from_str(title));
        if topmost {
            window.setLevel(NSFloatingWindowLevel);
        }

        if let Some(content_view) = window.contentView() {
            let label = NSTextField::wrappingLabelWithString(&NSString::from_str(body), mtm);
            label.setFrame(CGRect::new(
                CGPoint::new(16.0, 16.0),
                CGSize::new(488.0, 308.0),
            ));
            content_view.addSubview(&label);
        }

        window.center();
        window.makeKeyAndOrderFront(None);
        app.finishLaunching();

        while window.isVisible() && !STOP_REQUESTED.load(Ordering::Acquire) {
            let until = NSDate::dateWithTimeIntervalSinceNow(0.05);
            // SAFETY: `NSDefaultRunLoopMode` is a static Cocoa run-loop mode constant.
            let mode = unsafe { NSDefaultRunLoopMode };
            if let Some(event) = app.nextEventMatchingMask_untilDate_inMode_dequeue(
                NSEventMask::Any,
                Some(&until),
                mode,
                true,
            ) {
                app.sendEvent(&event);
                app.updateWindows();
            }
        }
        window.close();
        Ok(())
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod win_gui {
    use super::*;

    pub fn show_window(_title: &str, _body: &str, _topmost: bool) -> Result<(), AssistantError> {
        Err(AssistantError::Failed(
            "native assistant window requires Windows or macOS".into(),
        ))
    }
}

fn emit_error(err: &AssistantError) -> ExitCode {
    let payload = serde_json::json!({
        "error": {
            "code": err.code(),
            "message": err.message(),
        }
    });
    let _ = writeln!(io::stderr().lock(), "{payload}");
    ExitCode::from(err.exit_code())
}

pub fn run_cli(args: &[String]) -> ExitCode {
    let cmd = match parse_args(args) {
        Ok(c) => c,
        Err(err) => return emit_error(&err),
    };
    match cmd {
        CliCommand::Help => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        CliCommand::Portrait {
            character,
            always_on_top,
        } => {
            let body = format!(
                "立ち絵キャラクター: {character}\n最前面表示: {}",
                if always_on_top { "有効" } else { "通常" }
            );
            match win_gui::show_window(TITLE_PORTRAIT, &body, always_on_top) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => emit_error(&err),
            }
        }
        CliCommand::Notices { url, workspace } => {
            let endpoint = match Loopback::parse(&url) {
                Ok(e) => e,
                Err(_) => {
                    return emit_error(&AssistantError::Input(
                        "expected a numeric HTTP loopback URL",
                    ));
                }
            };
            let session = match read_session_env() {
                Ok(s) => s,
                Err(err) => return emit_error(&err),
            };
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(r) => r,
                Err(e) => {
                    return emit_error(&AssistantError::Failed(format!("runtime error: {e}")));
                }
            };
            let resp = match rt.block_on(endpoint.api_get(&session, "/api/v1/extension-notices")) {
                Ok(v) => v,
                Err(err) => return emit_error(&map_api_error(err)),
            };
            let payload: serde_json::Value = match serde_json::from_slice(&resp.body) {
                Ok(v) => v,
                Err(e) => {
                    return emit_error(&AssistantError::Failed(format!(
                        "invalid notices JSON: {e}"
                    )));
                }
            };
            let count = payload
                .get("notices")
                .and_then(|v| v.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            let body = format!("ワークスペース: {workspace}\n拡張通知: {count} 件");
            match win_gui::show_window(TITLE_NOTICES, &body, false) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => emit_error(&err),
            }
        }
        CliCommand::Terminal {
            url,
            workspace,
            pane,
            run,
        } => {
            let endpoint = match Loopback::parse(&url) {
                Ok(e) => e,
                Err(_) => {
                    return emit_error(&AssistantError::Input(
                        "expected a numeric HTTP loopback URL",
                    ));
                }
            };
            let session = match read_session_env() {
                Ok(s) => s,
                Err(err) => return emit_error(&err),
            };
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(r) => r,
                Err(e) => {
                    return emit_error(&AssistantError::Failed(format!("runtime error: {e}")));
                }
            };
            let path = format!("/api/v1/panes/{pane}/status");
            let resp = match rt.block_on(endpoint.api_get(&session, &path)) {
                Ok(v) => v,
                Err(err) => return emit_error(&map_api_error(err)),
            };
            let status: serde_json::Value = match serde_json::from_slice(&resp.body) {
                Ok(v) => v,
                Err(e) => {
                    return emit_error(&AssistantError::Failed(format!(
                        "invalid pane status JSON: {e}"
                    )));
                }
            };
            let live_run = status.get("run_id").and_then(|v| v.as_str()).unwrap_or("");
            let state_str = status
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown");
            if state_str != "running" || live_run != run.to_string() {
                return emit_error(&AssistantError::Failed(format!(
                    "target run unavailable (expected running {run}, server reported {state_str} {live_run})"
                )));
            }
            let body = format!(
                "ネイティブエージェント端末\nワークスペース: {workspace}\nペイン: {pane}\n実行 ID: {run}\n状態: {state_str}"
            );
            match win_gui::show_window(TITLE_TERMINAL, &body, false) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => emit_error(&err),
            }
        }
        CliCommand::Conversation {
            url,
            workspace,
            pane,
            run,
        } => {
            let endpoint = match Loopback::parse(&url) {
                Ok(e) => e,
                Err(_) => {
                    return emit_error(&AssistantError::Input(
                        "expected a numeric HTTP loopback URL",
                    ));
                }
            };
            let session = match read_session_env() {
                Ok(s) => s,
                Err(err) => return emit_error(&err),
            };
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(r) => r,
                Err(e) => {
                    return emit_error(&AssistantError::Failed(format!("runtime error: {e}")));
                }
            };
            let path = format!("/api/v1/panes/{pane}/status");
            let resp = match rt.block_on(endpoint.api_get(&session, &path)) {
                Ok(v) => v,
                Err(err) => return emit_error(&map_api_error(err)),
            };
            let status: serde_json::Value = match serde_json::from_slice(&resp.body) {
                Ok(v) => v,
                Err(e) => {
                    return emit_error(&AssistantError::Failed(format!(
                        "invalid pane status JSON: {e}"
                    )));
                }
            };
            let live_run = status.get("run_id").and_then(|v| v.as_str()).unwrap_or("");
            if live_run != run.to_string() {
                return emit_error(&AssistantError::Failed(format!(
                    "target run_id mismatch (expected {run}, server reported {live_run})"
                )));
            }
            let state_str = status
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown");
            let body = format!(
                "ワークスペース: {workspace}\nペイン: {pane}\n実行 ID: {run}\n状態: {state_str}"
            );
            match win_gui::show_window(TITLE_CONVERSATION, &body, false) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => emit_error(&err),
            }
        }
        CliCommand::Settings {
            config,
            theme,
            window_layer,
            tray_enabled,
            save,
        } => {
            let (path, is_default_path) = match config {
                Some(p) => (p, false),
                None => match default_settings_path() {
                    Ok(p) => (p, true),
                    Err(err) => return emit_error(&err),
                },
            };
            let mut current = match load_settings(&path) {
                Ok(s) => s,
                Err(err) => return emit_error(&err),
            };
            if let Some(t) = theme {
                current.theme = t;
            }
            if let Some(l) = window_layer {
                current.window_layer = l;
            }
            if let Some(tr) = tray_enabled {
                current.tray_enabled = tr;
            }
            if save {
                if let Err(err) = save_settings(&path, &current, is_default_path) {
                    return emit_error(&err);
                }
                let out = serde_json::json!({
                    "status": "saved",
                    "path": path.to_string_lossy(),
                    "settings": current,
                });
                let _ = writeln!(io::stdout().lock(), "{out}");
                return ExitCode::SUCCESS;
            }
            let topmost = current.window_layer == "always_on_top";
            let body = format!(
                "テーマ: {}\n窓レイヤー: {}\nトレイ常駐設定: {}",
                current.theme,
                current.window_layer,
                if current.tray_enabled {
                    "有効"
                } else {
                    "無効"
                }
            );
            match win_gui::show_window(TITLE_SETTINGS, &body, topmost) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => emit_error(&err),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn parse_args_validates_all_four_subcommands_and_exit_2_boundaries() {
        assert_eq!(parse_args(&s(&["--help"])), Ok(CliCommand::Help));
        assert!(parse_args(&s(&["portrait", "--character", "alice", "--always-on-top"])).is_ok());
        assert!(
            parse_args(&s(&[
                "notices",
                "--url",
                "http://127.0.0.1:4100",
                "--workspace",
                "11111111-1111-4111-8111-111111111111",
            ]))
            .is_ok()
        );
        assert_eq!(
            parse_args(&s(&[
                "terminal",
                "--url",
                "http://127.0.0.1:4100",
                "--workspace",
                "11111111-1111-4111-8111-111111111111",
                "--pane",
                "22222222-2222-4222-8222-222222222222",
                "--run",
                "33333333-3333-4333-8333-333333333333",
            ])),
            Ok(CliCommand::Terminal {
                url: "http://127.0.0.1:4100".into(),
                workspace: Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap(),
                pane: Uuid::parse_str("22222222-2222-4222-8222-222222222222").unwrap(),
                run: Uuid::parse_str("33333333-3333-4333-8333-333333333333").unwrap(),
            })
        );
        assert_eq!(
            parse_args(&s(&["terminal", "--help"])),
            Ok(CliCommand::Help)
        );
        assert!(
            parse_args(&s(&[
                "conversation",
                "--url",
                "http://127.0.0.1:4100",
                "--workspace",
                "11111111-1111-4111-8111-111111111111",
                "--pane",
                "22222222-2222-4222-8222-222222222222",
                "--run",
                "33333333-3333-4333-8333-333333333333",
            ]))
            .is_ok()
        );
        assert!(
            parse_args(&s(&[
                "settings",
                "--theme",
                "dark",
                "--window-layer",
                "always_on_top",
                "--tray-enabled",
                "true",
                "--save",
            ]))
            .is_ok()
        );

        for bad in [
            &[][..],
            &["bogus"],
            &["portrait", "--character", ""],
            &[
                "notices",
                "--url",
                "https://example.com",
                "--workspace",
                "11111111-1111-4111-8111-111111111111",
            ],
            &[
                "notices",
                "--url",
                "http://127.0.0.1:4100",
                "--workspace",
                "not-a-uuid",
            ],
            &["settings", "--theme", "neon"],
            &["settings", "--window-layer", "floating"],
            &["settings", "--tray-enabled", "yes"],
            &["settings", "--config", ""],
            &["terminal"],
            &["terminal", "--url", "https://example.com"],
            &[
                "terminal",
                "--url",
                "http://127.0.0.1:4100",
                "--workspace",
                "bad",
            ],
        ] {
            let err = parse_args(&s(bad)).unwrap_err();
            assert_eq!(err.exit_code(), 2, "case {bad:?} got {err:?}");
        }
    }

    #[test]
    fn settings_load_save_roundtrip_and_fail_closed_on_unknown_schema() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "soda-win-assistant-test-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("desktop.json");

        // Missing file -> defaults
        assert_eq!(load_settings(&cfg).unwrap(), DesktopSettings::default());

        // Save + reload
        let custom = DesktopSettings {
            schema: 1,
            theme: "dark".into(),
            window_layer: "always_on_top".into(),
            tray_enabled: true,
        };
        save_settings(&cfg, &custom, false).unwrap();
        assert_eq!(load_settings(&cfg).unwrap(), custom);

        // Unknown schema 2 -> fail closed (exit 1) without altering file
        let bad_bytes =
            br#"{"schema":2,"theme":"dark","window_layer":"normal","tray_enabled":false}"#;
        fs::write(&cfg, bad_bytes).unwrap();
        let err = load_settings(&cfg).unwrap_err();
        assert_eq!(err.exit_code(), 1);
        assert_eq!(fs::read(&cfg).unwrap(), bad_bytes);

        // Unknown field -> fail closed (exit 1)
        let unknown_field = br#"{"schema":1,"theme":"dark","window_layer":"normal","tray_enabled":false,"legacy":true}"#;
        fs::write(&cfg, unknown_field).unwrap();
        assert_eq!(load_settings(&cfg).unwrap_err().exit_code(), 1);

        let _ = fs::remove_dir_all(&dir);
    }
}
