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
       soda-desktop-assistant-win portrait [--character ID] [--always-on-top] [--url http://IP:PORT]\n\
       soda-desktop-assistant-win bubble [--url http://IP:PORT] [--always-on-top]\n\
       soda-desktop-assistant-win tools [--url http://IP:PORT] [--always-on-top]\n\
       soda-desktop-assistant-win notices --url http://IP:PORT --workspace UUID\n\
       soda-desktop-assistant-win terminal --url http://IP:PORT --workspace UUID --pane UUID --run UUID\n\
       soda-desktop-assistant-win conversation --url http://IP:PORT --workspace UUID --pane UUID --run UUID\n\
       soda-desktop-assistant-win settings [--config PATH] [--url http://IP:PORT] [--theme system|light|dark] [--window-layer normal|always_on_top] [--tray-enabled true|false] [--save]\n\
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
        url: Option<String>,
    },
    Bubble {
        url: Option<String>,
        always_on_top: bool,
        anchor: Option<(i32, i32, i32, i32)>,
    },
    Tools {
        url: Option<String>,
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
        url: Option<String>,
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
            let mut url: Option<String> = None;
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
                    "--url" => {
                        let Some(val) = rest.get(i + 1) else {
                            return Err(AssistantError::Input("missing value for --url"));
                        };
                        let _ = Loopback::parse(val).map_err(|_| {
                            AssistantError::Input("expected a numeric HTTP loopback URL")
                        })?;
                        url = Some(val.clone());
                        i += 2;
                    }
                    _ => return Err(AssistantError::Input("unknown flag for portrait")),
                }
            }
            Ok(CliCommand::Portrait {
                character,
                always_on_top,
                url,
            })
        }
        "bubble" | "tools" => {
            let mut url: Option<String> = None;
            let mut always_on_top = false;
            let mut anchor_x: Option<i32> = None;
            let mut anchor_y: Option<i32> = None;
            let mut anchor_w: Option<i32> = None;
            let mut anchor_h: Option<i32> = None;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--help" | "-h" => return Ok(CliCommand::Help),
                    "--always-on-top" => {
                        always_on_top = true;
                        i += 1;
                    }
                    "--url" => {
                        let Some(val) = rest.get(i + 1) else {
                            return Err(AssistantError::Input("missing value for --url"));
                        };
                        let _ = Loopback::parse(val).map_err(|_| {
                            AssistantError::Input("expected a numeric HTTP loopback URL")
                        })?;
                        url = Some(val.clone());
                        i += 2;
                    }
                    "--anchor-x" | "--anchor-y" | "--anchor-w" | "--anchor-h"
                        if cmd == "bubble" =>
                    {
                        let Some(val) = rest.get(i + 1) else {
                            return Err(AssistantError::Input("missing value for anchor flag"));
                        };
                        let parsed: i32 = val.parse().map_err(|_| {
                            AssistantError::Input("invalid integer for anchor flag")
                        })?;
                        match rest[i].as_str() {
                            "--anchor-x" => anchor_x = Some(parsed),
                            "--anchor-y" => anchor_y = Some(parsed),
                            "--anchor-w" => anchor_w = Some(parsed),
                            "--anchor-h" => anchor_h = Some(parsed),
                            _ => {}
                        }
                        i += 2;
                    }
                    _ => return Err(AssistantError::Input("unknown flag for bubble/tools")),
                }
            }
            if cmd == "bubble" {
                let anchor = match (anchor_x, anchor_y, anchor_w, anchor_h) {
                    (Some(x), Some(y), Some(w), Some(h)) if w > 0 && h > 0 => Some((x, y, w, h)),
                    _ => None,
                };
                Ok(CliCommand::Bubble {
                    url,
                    always_on_top,
                    anchor,
                })
            } else {
                Ok(CliCommand::Tools { url, always_on_top })
            }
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
            let mut url: Option<String> = None;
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
                    "--url" => {
                        let Some(val) = rest.get(i + 1) else {
                            return Err(AssistantError::Input("missing value for --url"));
                        };
                        let _ = Loopback::parse(val).map_err(|_| {
                            AssistantError::Input("expected a numeric HTTP loopback URL")
                        })?;
                        url = Some(val.clone());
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
                url,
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
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BeginPaint,
        COLOR_WINDOW, CreateBitmap, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DT_LEFT,
        DT_WORDBREAK, DeleteDC, DeleteObject, DrawTextW, EndPaint, GetDC, HBITMAP, HBRUSH,
        PAINTSTRUCT, ReleaseDC, SelectObject, UpdateWindow,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
        Shell_NotifyIconW, ShellExecuteW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CW_USEDEFAULT, CreateIconIndirect, CreatePopupMenu, CreateWindowExW,
        DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetClientRect,
        GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowRect, HICON, HWND_NOTOPMOST,
        HWND_TOPMOST, ICONINFO, IDC_ARROW, KillTimer, LoadCursorW, MF_CHECKED, MF_SEPARATOR,
        MF_STRING, MF_UNCHECKED, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
        SPI_GETWORKAREA, SPI_SETWORKAREA, SW_HIDE, SW_SHOW, SW_SHOWNORMAL, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW, SetForegroundWindow, SetTimer,
        SetWindowPos, ShowWindow, SystemParametersInfoW, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
        TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, ULW_ALPHA, UpdateLayeredWindow, WM_APP,
        WM_CAPTURECHANGED, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_DISPLAYCHANGE,
        WM_DPICHANGED, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
        WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW, WS_POPUP,
    };

    const WM_TRAY: u32 = WM_APP + 1;
    const TRAY_UID: u32 = 1;
    const TIMER_ANIM_ID: usize = 1;
    const TIMER_LIVE_SYNC_ID: usize = 2;
    const TIMER_DISPLAY_RECONCILE_ID: usize = 3;
    const IDM_TOGGLE_VISIBILITY: usize = 1001;
    const IDM_TOGGLE_TOPMOST: usize = 1002;
    const IDM_RESET_POS: usize = 1003;
    const IDM_CHAR_FEMALE: usize = 1010;
    const IDM_CHAR_MALE: usize = 1011;
    const IDM_CHAR_ROBOT: usize = 1012;
    const IDM_CHAR_SODA_ICON: usize = 1013;
    const IDM_CHAR_CUSTOM_BASE: usize = 1200;
    const IDM_CHAR_CUSTOM_MAX: usize = 1263;
    const IDM_OPEN_BUBBLE: usize = 1018;
    const IDM_OPEN_TOOLS: usize = 1019;
    const IDM_OPEN_SETTINGS: usize = 1020;
    const IDM_OPEN_WEBVIEW: usize = 1022;
    const IDM_OPEN_BROWSER: usize = 1021;
    const IDM_EXIT: usize = 1099;

    const IDC_CHK_TOPMOST: usize = 2001;
    const IDC_CHK_TRAY: usize = 2002;
    const IDC_BTN_SAVE: usize = 2003;
    const IDC_BTN_CLOSE: usize = 2004;

    const BS_AUTOCHECKBOX: u32 = 0x0003;
    const BS_PUSHBUTTON: u32 = 0x0000;
    const BM_GETCHECK: u32 = 0x00F0;
    const BM_SETCHECK: u32 = 0x00F1;
    const BST_CHECKED: usize = 1;

    const PNG_FEMALE: &[u8] = include_bytes!("../assets/captain-female.png");
    const PNG_MALE: &[u8] = include_bytes!("../assets/captain-male.png");
    const PNG_ROBOT: &[u8] = include_bytes!("../assets/captain-robot.png");

    struct PortraitState {
        hwnd: HWND,
        character: String,
        character_size: u32,
        idle_floating: bool,
        hide_on_fullscreen: bool,
        reduced_motion: bool,
        icon_rotation: bool,
        smooth_sx: f32,
        smooth_sy: f32,
        smooth_ty: f32,
        topmost: bool,
        visible: bool,
        width: i32,
        height: i32,
        base_bgra: Vec<u8>,
        talk_bgra: Option<Vec<u8>>,
        blink_bgra: Option<Vec<u8>>,
        anim_start: std::time::Instant,
        bounce_start: Option<std::time::Instant>,
        server_url: Option<String>,
        tray_icon: HICON,
        dragging: bool,
        drag_moved: bool,
        drag_start_cursor: POINT,
        drag_start_win: POINT,
        last_work_area: Option<super::WorkArea>,
        rel_anchor: Option<(f64, f64)>,
        last_dpi: u32,
    }

    struct SettingsUiState {
        path: PathBuf,
        is_default_path: bool,
        settings: DesktopSettings,
        chk_topmost: HWND,
        chk_tray: HWND,
    }

    thread_local! {
        static BODY_WIDE: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
        static PORTRAIT_STATE: RefCell<Option<PortraitState>> = const { RefCell::new(None) };
        static SETTINGS_STATE: RefCell<Option<SettingsUiState>> = const { RefCell::new(None) };
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn png_bytes_for(character: &str) -> &'static [u8] {
        match character {
            "captain-male" => PNG_MALE,
            "captain-robot" => PNG_ROBOT,
            _ => PNG_FEMALE,
        }
    }

    /// Visible artwork crop frames matching TS `builtinCharacters.ts`.
    fn builtin_crop_frame(character: &str) -> Option<(u32, u32, u32, u32)> {
        match character {
            "captain-male" => Some((105, 22, 735, 1501)),
            "captain-female" => Some((133, 6, 732, 1521)),
            "captain-robot" => Some((150, 10, 870, 1359)),
            _ => None,
        }
    }

    /// Decode PNG to RGBA8, optionally crop to visible artwork frame, and resize cleanly
    /// fitting the longest side to `target_size` as premultiplied BGRA.
    fn decode_scaled_bgra(png_bytes: &[u8], target_h: u32) -> Result<(u32, u32, Vec<u8>), String> {
        decode_scaled_bgra_cropped(png_bytes, target_h, None)
    }

    fn decode_scaled_bgra_cropped(
        png_bytes: &[u8],
        target_size: u32,
        crop: Option<(u32, u32, u32, u32)>,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder
            .read_info()
            .map_err(|e| format!("png decode header: {e}"))?;
        let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
        let info = reader
            .next_frame(&mut buf)
            .map_err(|e| format!("png decode frame: {e}"))?;
        let full_w = info.width;
        let full_h = info.height;
        let bytes = &buf[..info.buffer_size()];
        let full_rgba: Vec<u8> = match info.color_type {
            png::ColorType::Rgba => bytes.to_vec(),
            png::ColorType::Rgb => {
                let mut out = Vec::with_capacity((full_w * full_h * 4) as usize);
                for px in bytes.chunks_exact(3) {
                    out.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
                out
            }
            png::ColorType::GrayscaleAlpha => {
                let mut out = Vec::with_capacity((full_w * full_h * 4) as usize);
                for px in bytes.chunks_exact(2) {
                    out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
                out
            }
            png::ColorType::Grayscale => {
                let mut out = Vec::with_capacity((full_w * full_h * 4) as usize);
                for &g in bytes {
                    out.extend_from_slice(&[g, g, g, 255]);
                }
                out
            }
            _ => return Err("unsupported png color type".into()),
        };

        let (cx, cy, src_w, src_h) = match crop {
            Some((x, y, w, h)) if x + w <= full_w && y + h <= full_h && w > 0 && h > 0 => {
                (x, y, w, h)
            }
            _ => (0, 0, full_w, full_h),
        };
        let rgba: Vec<u8> = if cx == 0 && cy == 0 && src_w == full_w && src_h == full_h {
            full_rgba
        } else {
            let mut cropped = vec![0u8; (src_w * src_h * 4) as usize];
            for row in 0..src_h {
                let src_off = (((cy + row) * full_w + cx) * 4) as usize;
                let dst_off = ((row * src_w) * 4) as usize;
                let row_bytes = (src_w * 4) as usize;
                cropped[dst_off..dst_off + row_bytes]
                    .copy_from_slice(&full_rgba[src_off..src_off + row_bytes]);
            }
            cropped
        };

        let long_side = target_size.max(16);
        let (dst_w, dst_h) = if src_h >= src_w {
            let dh = long_side;
            let dw =
                (((src_w as f64) * (dh as f64) / (src_h.max(1) as f64)).round() as u32).max(16);
            (dw, dh)
        } else {
            let dw = long_side;
            let dh =
                (((src_h as f64) * (dw as f64) / (src_w.max(1) as f64)).round() as u32).max(16);
            (dw, dh)
        };
        let mut bgra = vec![0u8; (dst_w * dst_h * 4) as usize];
        let sx_scale = src_w as f64 / dst_w as f64;
        let sy_scale = src_h as f64 / dst_h as f64;
        for y in 0..dst_h {
            let sy0 = ((y as f64) * sy_scale).floor() as u32;
            let sy1 = ((((y + 1) as f64) * sy_scale).ceil() as u32)
                .min(src_h)
                .max(sy0 + 1);
            for x in 0..dst_w {
                let sx0 = ((x as f64) * sx_scale).floor() as u32;
                let sx1 = ((((x + 1) as f64) * sx_scale).ceil() as u32)
                    .min(src_w)
                    .max(sx0 + 1);
                let mut r_sum = 0u64;
                let mut g_sum = 0u64;
                let mut b_sum = 0u64;
                let mut a_sum = 0u64;
                let mut count = 0u64;
                for sy in sy0..sy1 {
                    for sx in sx0..sx1 {
                        let idx = ((sy * src_w + sx) * 4) as usize;
                        let a = rgba[idx + 3] as u64;
                        r_sum += (rgba[idx] as u64) * a;
                        g_sum += (rgba[idx + 1] as u64) * a;
                        b_sum += (rgba[idx + 2] as u64) * a;
                        a_sum += a;
                        count += 1;
                    }
                }
                let a = (a_sum / count.max(1)).min(255) as u8;
                let (r, g, b) = if a_sum > 0 {
                    let premul = a as u64;
                    let r = ((r_sum / a_sum) * premul / 255).min(255) as u8;
                    let g = ((g_sum / a_sum) * premul / 255).min(255) as u8;
                    let b = ((b_sum / a_sum) * premul / 255).min(255) as u8;
                    (r, g, b)
                } else {
                    (0, 0, 0)
                };
                let dst = ((y * dst_w + x) * 4) as usize;
                bgra[dst] = b;
                bgra[dst + 1] = g;
                bgra[dst + 2] = r;
                bgra[dst + 3] = a;
            }
        }
        Ok((dst_w, dst_h, bgra))
    }

    unsafe fn create_bgra_dib(
        hdc: windows_sys::Win32::Graphics::Gdi::HDC,
        w: i32,
        h: i32,
        bgra: &[u8],
    ) -> Option<HBITMAP> {
        let mut bi: BITMAPINFO = unsafe { zeroed() };
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = -h;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut std::ffi::c_void = null_mut();
        let hbm = unsafe { CreateDIBSection(hdc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
        if hbm.is_null() || bits.is_null() {
            return None;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len());
        }
        Some(hbm)
    }

    fn rgba_to_premul_bgra(rgba: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; rgba.len()];
        for (src, dst) in rgba.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
            let a = src[3] as u32;
            dst[0] = ((src[2] as u32 * a) / 255) as u8;
            dst[1] = ((src[1] as u32 * a) / 255) as u8;
            dst[2] = ((src[0] as u32 * a) / 255) as u8;
            dst[3] = src[3];
        }
        out
    }

    fn decode_character_bgra(
        character: &str,
        target_h: u32,
        angle_rad: f32,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        if character == "sodashitsu-icon" {
            let side = target_h.max(16);
            let rgba = crate::windows_native_ui::render_sodashitsu_icon_rgba(side, angle_rad);
            return Ok((side, side, rgba_to_premul_bgra(&rgba)));
        }
        if let Some(custom_png) = crate::windows_native_ui::custom_character_png_bytes(character) {
            return decode_scaled_bgra(&custom_png, target_h);
        }
        decode_scaled_bgra_cropped(
            png_bytes_for(character),
            target_h,
            builtin_crop_frame(character),
        )
    }

    /// Scales a premultiplied BGRA portrait with bottom-right feet anchored and optional vertical
    /// floating translation `ty_px` (matching TS `character.js`).
    fn scale_anchored_bgra_offset(
        src: &[u8],
        w: i32,
        h: i32,
        sx: f32,
        sy: f32,
        ty_px: f32,
        center_anchor: bool,
    ) -> Vec<u8> {
        let mut out = vec![0u8; (w * h * 4) as usize];
        let ax = if center_anchor {
            w as f32 * 0.5
        } else {
            w as f32
        };
        let ay = if center_anchor {
            h as f32 * 0.5
        } else {
            h as f32
        };
        let inv_sx = 1.0 / sx.max(0.1);
        let inv_sy = 1.0 / sy.max(0.1);
        for dy in 0..h {
            let fy = ay + ((dy as f32 - ty_px) - ay) * inv_sy;
            let sy_i = fy.round() as i32;
            if sy_i < 0 || sy_i >= h {
                continue;
            }
            for dx in 0..w {
                let fx = ax + (dx as f32 - ax) * inv_sx;
                let sx_i = fx.round() as i32;
                if sx_i < 0 || sx_i >= w {
                    continue;
                }
                let si = ((sy_i * w + sx_i) * 4) as usize;
                let di = ((dy * w + dx) * 4) as usize;
                out[di..di + 4].copy_from_slice(&src[si..si + 4]);
            }
        }
        out
    }

    fn scale_anchored_bgra(
        src: &[u8],
        w: i32,
        h: i32,
        sx: f32,
        sy: f32,
        center_anchor: bool,
    ) -> Vec<u8> {
        scale_anchored_bgra_offset(src, w, h, sx, sy, 0.0, center_anchor)
    }

    unsafe fn upload_portrait_bgra(hwnd: HWND, w: i32, h: i32, bgra: &[u8], reset_pos: bool) {
        let screen_dc = unsafe { GetDC(null_mut()) };
        if screen_dc.is_null() {
            return;
        }
        let mem_dc = unsafe { CreateCompatibleDC(screen_dc) };
        let hbm = unsafe { create_bgra_dib(screen_dc, w, h, bgra) };
        let Some(hbm) = hbm else {
            unsafe {
                DeleteDC(mem_dc);
                ReleaseDC(null_mut(), screen_dc);
            }
            return;
        };
        let old = unsafe { SelectObject(mem_dc, hbm) };
        let (x, y) = if reset_pos {
            bottom_right_pos(w, h)
        } else {
            let mut rect: RECT = unsafe { zeroed() };
            if unsafe { GetWindowRect(hwnd, &mut rect) } != 0 {
                (rect.left, rect.top)
            } else {
                bottom_right_pos(w, h)
            }
        };
        let dst_pt = POINT { x, y };
        let src_pt = POINT { x: 0, y: 0 };
        let sz = SIZE { cx: w, cy: h };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            UpdateLayeredWindow(
                hwnd, screen_dc, &dst_pt, &sz, mem_dc, &src_pt, 0, &blend, ULW_ALPHA,
            );
            SelectObject(mem_dc, old);
            DeleteObject(hbm);
            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);
        }
    }

    unsafe fn create_tray_icon(character: &str) -> HICON {
        let Ok((w, h, bgra)) = decode_character_bgra(character, 32, 0.0) else {
            return null_mut();
        };
        let screen_dc = unsafe { GetDC(null_mut()) };
        if screen_dc.is_null() {
            return null_mut();
        }
        let color_bmp = unsafe { create_bgra_dib(screen_dc, w as i32, h as i32, &bgra) };
        unsafe { ReleaseDC(null_mut(), screen_dc) };
        let Some(color_bmp) = color_bmp else {
            return null_mut();
        };
        let mask_bmp = unsafe { CreateBitmap(w as i32, h as i32, 1, 1, null()) };
        let icon = if !mask_bmp.is_null() {
            let info = ICONINFO {
                fIcon: 1,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask_bmp,
                hbmColor: color_bmp,
            };
            let h = unsafe { CreateIconIndirect(&info) };
            unsafe { DeleteObject(mask_bmp) };
            h
        } else {
            null_mut()
        };
        unsafe { DeleteObject(color_bmp) };
        icon
    }

    fn bottom_right_pos(w: i32, h: i32) -> (i32, i32) {
        let mut work: RECT = unsafe { zeroed() };
        let ok = unsafe {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut _, 0)
        };
        if ok != 0 {
            let x = (work.right - w - 16).max(work.left);
            let y = (work.bottom - h - 8).max(work.top);
            (x, y)
        } else {
            (100, 100)
        }
    }

    fn current_work_area_for(hwnd: HWND) -> Option<super::WorkArea> {
        let mon = unsafe {
            windows_sys::Win32::Graphics::Gdi::MonitorFromWindow(
                hwnd,
                windows_sys::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST,
            )
        };
        if !mon.is_null() {
            let mut mi: windows_sys::Win32::Graphics::Gdi::MONITORINFO = unsafe { zeroed() };
            mi.cbSize =
                std::mem::size_of::<windows_sys::Win32::Graphics::Gdi::MONITORINFO>() as u32;
            if unsafe { windows_sys::Win32::Graphics::Gdi::GetMonitorInfoW(mon, &mut mi) } != 0
                && mi.rcWork.right > mi.rcWork.left
                && mi.rcWork.bottom > mi.rcWork.top
            {
                return Some(super::WorkArea {
                    left: mi.rcWork.left,
                    top: mi.rcWork.top,
                    right: mi.rcWork.right,
                    bottom: mi.rcWork.bottom,
                });
            }
        }
        let mut work: RECT = unsafe { zeroed() };
        if unsafe {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut _, 0)
        } != 0
            && work.right > work.left
            && work.bottom > work.top
        {
            return Some(super::WorkArea {
                left: work.left,
                top: work.top,
                right: work.right,
                bottom: work.bottom,
            });
        }
        None
    }

    fn record_portrait_anchor(hwnd: HWND) {
        let mut wr: RECT = unsafe { zeroed() };
        if unsafe { GetWindowRect(hwnd, &mut wr) } == 0 {
            return;
        }
        let Some(area) = current_work_area_for(hwnd) else {
            return;
        };
        PORTRAIT_STATE.with(|cell| {
            if let Some(st) = cell.borrow_mut().as_mut() {
                st.last_work_area = Some(area);
                st.rel_anchor = Some(super::relative_anchor_in_work_area(
                    (wr.left, wr.top),
                    (st.width, st.height),
                    area,
                ));
                let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd) };
                if dpi >= 96 {
                    st.last_dpi = dpi;
                }
            }
        });
    }

    fn reconcile_portrait_display(hwnd: HWND, only_if_drifted: bool) {
        let Some(new_area) = current_work_area_for(hwnd) else {
            return;
        };
        let mut wr: RECT = unsafe { zeroed() };
        if unsafe { GetWindowRect(hwnd, &mut wr) } == 0 {
            return;
        }
        let cur_dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd) };
        let snapshot = PORTRAIT_STATE.with(|cell| {
            let guard = cell.borrow();
            let st = guard.as_ref()?;
            if st.dragging {
                return None;
            }
            Some((
                st.character.clone(),
                st.character_size,
                st.width,
                st.height,
                st.last_work_area,
                st.rel_anchor,
                st.last_dpi,
            ))
        });
        let Some((character, char_size, mut w, mut h, prev_area, anchor, prev_dpi)) = snapshot
        else {
            return;
        };

        let dpi_changed = cur_dpi >= 96 && prev_dpi >= 96 && cur_dpi != prev_dpi;
        let area_changed = prev_area != Some(new_area);
        let out_of_bounds = wr.left < new_area.left
            || wr.top < new_area.top
            || wr.left + w > new_area.right
            || wr.top + h > new_area.bottom;
        if only_if_drifted && !dpi_changed && !area_changed && !out_of_bounds {
            return;
        }

        if dpi_changed
            && let Some((nw, nh, bgra)) =
                unsafe { render_layered_portrait_sized(hwnd, &character, char_size, false) }
        {
            w = nw;
            h = nh;
            PORTRAIT_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    st.width = nw;
                    st.height = nh;
                    st.base_bgra = bgra;
                    st.talk_bgra =
                        load_talk_variant_bgra(&st.character, nh.max(1) as u32, &st.base_bgra);
                    st.blink_bgra =
                        load_blink_variant_bgra(&st.character, nh.max(1) as u32, &st.base_bgra);
                    st.last_dpi = cur_dpi;
                }
            });
        }

        let (nx, ny) =
            super::reconcile_position((wr.left, wr.top), (w, h), prev_area, anchor, new_area);
        let moved = nx != wr.left || ny != wr.top;
        if moved {
            unsafe {
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    nx,
                    ny,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            crate::windows_native_ui::save_portrait_position(nx, ny);
        }
        PORTRAIT_STATE.with(|cell| {
            if let Some(st) = cell.borrow_mut().as_mut() {
                st.last_work_area = Some(new_area);
                if st.rel_anchor.is_none() {
                    st.rel_anchor = Some(super::relative_anchor_in_work_area(
                        (nx, ny),
                        (w, h),
                        new_area,
                    ));
                }
                if cur_dpi >= 96 {
                    st.last_dpi = cur_dpi;
                }
            }
        });
        if moved || area_changed || dpi_changed {
            crate::windows_native_ui::on_display_changed();
        }
    }

    unsafe fn render_layered_portrait_sized(
        hwnd: HWND,
        character: &str,
        size_px: u32,
        reset_pos: bool,
    ) -> Option<(i32, i32, Vec<u8>)> {
        let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd) };
        let scale = if dpi >= 96 {
            (dpi as f32 / 96.0).clamp(1.0, 4.0)
        } else {
            1.0
        };
        let logical_h = size_px.clamp(64, 512);
        let target_h = ((logical_h as f32) * scale).round().max(120.0) as u32;
        let (w, h, bgra) = decode_character_bgra(character, target_h, 0.0).ok()?;
        let w = w as i32;
        let h = h as i32;
        unsafe { upload_portrait_bgra(hwnd, w, h, &bgra, reset_pos) };
        Some((w, h, bgra))
    }

    unsafe fn render_layered_portrait(
        hwnd: HWND,
        character: &str,
        reset_pos: bool,
    ) -> Option<(i32, i32, Vec<u8>)> {
        let size_px = PORTRAIT_STATE
            .with(|cell| cell.borrow().as_ref().map(|st| st.character_size))
            .unwrap_or(220);
        unsafe { render_layered_portrait_sized(hwnd, character, size_px, reset_pos) }
    }

    fn is_other_app_fullscreen(self_hwnd: HWND) -> bool {
        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
        static LAST_CHECK_MS: AtomicU64 = AtomicU64::new(0);
        static CACHED_FS: AtomicBool = AtomicBool::new(false);
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let prev = LAST_CHECK_MS.load(Ordering::Relaxed);
        if now_ms.saturating_sub(prev) < 2000 {
            return CACHED_FS.load(Ordering::Relaxed);
        }
        LAST_CHECK_MS.store(now_ms, Ordering::Relaxed);
        let result = (|| {
            let fg = unsafe { GetForegroundWindow() };
            if fg.is_null() || fg == self_hwnd {
                return false;
            }
            let shell = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetShellWindow() };
            if !shell.is_null() && fg == shell {
                return false;
            }
            let mut class_buf = [0u16; 64];
            let class_len = unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW(
                    fg,
                    class_buf.as_mut_ptr(),
                    class_buf.len() as i32,
                )
            };
            if class_len > 0 {
                let cname = String::from_utf16_lossy(&class_buf[..class_len as usize]);
                if matches!(
                    cname.as_str(),
                    "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
                ) {
                    return false;
                }
            }
            let mon = unsafe {
                windows_sys::Win32::Graphics::Gdi::MonitorFromWindow(
                    fg,
                    windows_sys::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST,
                )
            };
            if mon.is_null() {
                return false;
            }
            let mut mi: windows_sys::Win32::Graphics::Gdi::MONITORINFO = unsafe { zeroed() };
            mi.cbSize =
                std::mem::size_of::<windows_sys::Win32::Graphics::Gdi::MONITORINFO>() as u32;
            if unsafe { windows_sys::Win32::Graphics::Gdi::GetMonitorInfoW(mon, &mut mi) } == 0 {
                return false;
            }
            let mut r: RECT = unsafe { zeroed() };
            if unsafe { GetWindowRect(fg, &mut r) } == 0 {
                return false;
            }
            r.left <= mi.rcMonitor.left
                && r.top <= mi.rcMonitor.top
                && r.right >= mi.rcMonitor.right
                && r.bottom >= mi.rcMonitor.bottom
        })();
        CACHED_FS.store(result, Ordering::Relaxed);
        result
    }

    fn tick_portrait_animation(hwnd: HWND) {
        let fs_active = is_other_app_fullscreen(hwnd);
        crate::windows_native_ui::set_fullscreen_active(fs_active);
        let hide_on_fs = PORTRAIT_STATE.with(|cell| {
            cell.borrow()
                .as_ref()
                .is_some_and(|st| st.hide_on_fullscreen && st.visible)
        });
        if hide_on_fs {
            unsafe {
                let is_vis =
                    windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd) != 0;
                if fs_active && is_vis {
                    ShowWindow(hwnd, SW_HIDE);
                    return;
                } else if !fs_active && !is_vis {
                    ShowWindow(
                        hwnd,
                        windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNOACTIVATE,
                    );
                }
            }
        }
        if fs_active && hide_on_fs {
            return;
        }
        let frame = PORTRAIT_STATE.with(|cell| {
            let mut guard = cell.borrow_mut();
            let st = guard.as_mut()?;
            if !st.visible || st.dragging || st.width <= 0 || st.height <= 0 {
                return None;
            }
            if st.hide_on_fullscreen && is_other_app_fullscreen(hwnd) {
                return None;
            }
            let now = std::time::Instant::now();
            let t_ms = now.duration_since(st.anim_start).as_secs_f32() * 1000.0;
            let bounce_beat = if let Some(bs) = st.bounce_start {
                let elapsed = now.duration_since(bs).as_secs_f32() * 1000.0;
                if elapsed < 900.0 {
                    (elapsed / 180.0 * std::f32::consts::PI).sin().abs() * (-elapsed / 320.0).exp()
                } else {
                    st.bounce_start = None;
                    0.0
                }
            } else {
                0.0
            };
            if st.character == "sodashitsu-icon" {
                let angle = if st.icon_rotation && !st.reduced_motion {
                    (t_ms / 16000.0) * std::f32::consts::TAU
                } else {
                    0.0
                };
                let rgba =
                    crate::windows_native_ui::render_sodashitsu_icon_rgba(st.width as u32, angle);
                let mut bgra = rgba_to_premul_bgra(&rgba);
                if bounce_beat > 0.001 && !st.reduced_motion {
                    let s = 1.0 - 0.065 * bounce_beat;
                    bgra = scale_anchored_bgra(&bgra, st.width, st.height, s, s, true);
                }
                Some((st.width, st.height, bgra))
            } else {
                if st.base_bgra.is_empty() {
                    return None;
                }
                // Match TS `character.js:24-34`: subtle always-on breathing + optional vertical float
                // + working-mode motion + exponential smoothing (0.3).
                let (mut target_sx, mut target_sy, target_ty) = if st.reduced_motion {
                    (1.0f32, 1.0f32, 0.0f32)
                } else {
                    let phase = (t_ms / 1150.0 + 0.6).sin();
                    let sx = 1.0 - 0.004 * (1.0 - phase) * 0.5;
                    let sy = 1.0 - 0.009 * (1.0 + phase) * 0.5;
                    let ty = if st.idle_floating {
                        4.0 * (1.0 + (t_ms / 1400.0).cos())
                    } else {
                        0.0
                    };
                    (sx, sy, ty)
                };
                if !st.reduced_motion && crate::windows_native_ui::any_agent_working() {
                    target_sy -= 0.012 * (1.0 + (t_ms / 420.0).sin()) * 0.5;
                    target_sx -= 0.006 * (1.0 + (t_ms / 640.0).sin()) * 0.5;
                }
                let mut use_talk = false;
                if bounce_beat > 0.001 && !st.reduced_motion {
                    target_sy -= 0.065 * bounce_beat;
                    target_sx -= 0.012 * bounce_beat;
                    use_talk = st.talk_bgra.is_some();
                } else if crate::windows_native_ui::is_voice_speaking() {
                    let speak_wave = (t_ms / 110.0).sin();
                    let speak_beat = speak_wave.abs();
                    if !st.reduced_motion {
                        target_sy -= 0.032 * speak_beat;
                        target_sx -= 0.008 * speak_beat;
                    }
                    use_talk = speak_wave > -0.15 && st.talk_bgra.is_some();
                }
                let emotion = crate::windows_native_ui::current_emotion();
                if emotion != 0 && !use_talk && !st.reduced_motion {
                    let emo_wave = (t_ms / 180.0).sin().abs();
                    target_sy -= 0.025 * emo_wave;
                    use_talk = st.talk_bgra.is_some();
                }
                st.smooth_sx += (target_sx - st.smooth_sx) * 0.3;
                st.smooth_sy += (target_sy - st.smooth_sy) * 0.3;
                st.smooth_ty += (target_ty - st.smooth_ty) * 0.3;
                let is_blinking =
                    !use_talk && st.blink_bgra.is_some() && (((t_ms as u64) + 1100) % 3700) < 130;
                let src = if use_talk {
                    st.talk_bgra.as_deref().unwrap_or(&st.base_bgra)
                } else if is_blinking {
                    st.blink_bgra.as_deref().unwrap_or(&st.base_bgra)
                } else {
                    &st.base_bgra
                };
                let bgra = scale_anchored_bgra_offset(
                    src,
                    st.width,
                    st.height,
                    st.smooth_sx,
                    st.smooth_sy,
                    st.smooth_ty,
                    false,
                );
                Some((st.width, st.height, bgra))
            }
        });
        if let Some((w, h, bgra)) = frame {
            unsafe { upload_portrait_bgra(hwnd, w, h, &bgra, false) };
        }
    }

    fn alpha_composite_bgra(base: &[u8], overlay: &[u8]) -> Vec<u8> {
        let mut out = base.to_vec();
        for (dst, src) in out.chunks_exact_mut(4).zip(overlay.chunks_exact(4)) {
            let sa = src[3] as u32;
            if sa == 0 {
                continue;
            }
            if sa == 255 {
                dst.copy_from_slice(src);
                continue;
            }
            let inv = 255 - sa;
            dst[0] = (src[0] as u32 + (dst[0] as u32 * inv) / 255).min(255) as u8;
            dst[1] = (src[1] as u32 + (dst[1] as u32 * inv) / 255).min(255) as u8;
            dst[2] = (src[2] as u32 + (dst[2] as u32 * inv) / 255).min(255) as u8;
            dst[3] = (sa + (dst[3] as u32 * inv) / 255).min(255) as u8;
        }
        out
    }

    fn composite_optional_layer(
        parent: &std::path::Path,
        candidates: &[&str],
        target_h: u32,
        canvas: &mut [u8],
    ) -> bool {
        for name in candidates {
            let cand = parent.join(name);
            if cand.is_file()
                && let Ok(bytes) = std::fs::read(&cand)
                && let Ok((_, _, bgra)) = decode_scaled_bgra(&bytes, target_h)
                && bgra.len() == canvas.len()
            {
                let merged = alpha_composite_bgra(canvas, &bgra);
                canvas.copy_from_slice(&merged);
                return true;
            }
        }
        false
    }

    fn load_blink_variant_bgra(
        character: &str,
        target_h: u32,
        base_bgra: &[u8],
    ) -> Option<Vec<u8>> {
        let png_path = crate::windows_native_ui::custom_character_png_path(character)?;
        let parent_root = png_path.parent()?;
        let slug = character.strip_prefix("custom:").unwrap_or(character);
        let char_sub = parent_root.join(slug);
        let parent = if char_sub.is_dir() {
            char_sub.as_path()
        } else {
            parent_root
        };
        let mut canvas = base_bgra.to_vec();
        let mut matched = false;
        let _ = composite_optional_layer(parent, &["brow.png", "brows.png"], target_h, &mut canvas);
        if composite_optional_layer(
            parent,
            &["eye_close.png", "eye_blink.png", "eyes_closed.png"],
            target_h,
            &mut canvas,
        ) {
            matched = true;
            let _ = composite_optional_layer(
                parent,
                &["mouth.png", "mouth_close.png"],
                target_h,
                &mut canvas,
            );
        } else if composite_optional_layer(
            parent,
            &["blink.png", "close.png"],
            target_h,
            &mut canvas,
        ) {
            matched = true;
        }
        matched.then_some(canvas)
    }

    fn load_talk_variant_bgra(character: &str, target_h: u32, base_bgra: &[u8]) -> Option<Vec<u8>> {
        let png_path = crate::windows_native_ui::custom_character_png_path(character)?;
        let parent_root = png_path.parent()?;
        let slug = character.strip_prefix("custom:").unwrap_or(character);
        let char_sub = parent_root.join(slug);
        let parent = if char_sub.is_dir() {
            char_sub.as_path()
        } else {
            parent_root
        };
        let mut canvas = base_bgra.to_vec();
        let mut matched = false;
        let _ = composite_optional_layer(parent, &["brow.png", "brows.png"], target_h, &mut canvas);
        let _ =
            composite_optional_layer(parent, &["eye.png", "eye_open.png"], target_h, &mut canvas);
        if composite_optional_layer(
            parent,
            &[
                "mouth_open.png",
                "talk.png",
                "open.png",
                "happy.png",
                "smile.png",
            ],
            target_h,
            &mut canvas,
        ) {
            matched = true;
        }
        matched.then_some(canvas)
    }

    unsafe fn set_tray_icon(hwnd: HWND, icon: HICON, modify: bool) {
        let mut nid: NOTIFYICONDATAW = unsafe { zeroed() };
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_UID;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = icon;
        let tip = to_wide("操舵室 デスクトップアシスタント");
        let n = tip.len().min(nid.szTip.len());
        nid.szTip[..n].copy_from_slice(&tip[..n]);
        unsafe {
            Shell_NotifyIconW(if modify { NIM_MODIFY } else { NIM_ADD }, &nid);
        }
    }

    unsafe fn remove_tray_icon(hwnd: HWND) {
        let mut nid: NOTIFYICONDATAW = unsafe { zeroed() };
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_UID;
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }

    unsafe fn show_context_menu(hwnd: HWND) {
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return;
        }
        let (visible, topmost, character, has_url) = PORTRAIT_STATE.with(|cell| {
            let guard = cell.borrow();
            match guard.as_ref() {
                Some(st) => (
                    st.visible,
                    st.topmost,
                    st.character.clone(),
                    st.server_url.is_some(),
                ),
                None => (true, true, "captain-female".to_owned(), false),
            }
        });
        let add_item = |flags: u32, id: usize, label: &str| {
            let w = to_wide(label);
            unsafe { AppendMenuW(menu, flags, id, w.as_ptr()) };
        };
        add_item(
            MF_STRING,
            IDM_TOGGLE_VISIBILITY,
            if visible {
                "立ち絵を隠す"
            } else {
                "立ち絵を表示"
            },
        );
        add_item(
            MF_STRING | if topmost { MF_CHECKED } else { MF_UNCHECKED },
            IDM_TOGGLE_TOPMOST,
            "常に手前に表示",
        );
        add_item(MF_STRING, IDM_RESET_POS, "右下に戻す");
        unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) };
        add_item(
            MF_STRING
                | if character == "captain-female" || character == "default" {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            IDM_CHAR_FEMALE,
            "女性船長",
        );
        add_item(
            MF_STRING
                | if character == "captain-male" {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            IDM_CHAR_MALE,
            "男性船長",
        );
        add_item(
            MF_STRING
                | if character == "captain-robot" {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            IDM_CHAR_ROBOT,
            "ロボット船長",
        );
        add_item(
            MF_STRING
                | if character == "sodashitsu-icon" {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            IDM_CHAR_SODA_ICON,
            "操舵室アイコン",
        );
        for (idx, custom) in crate::windows_native_ui::list_custom_characters()
            .into_iter()
            .take(IDM_CHAR_CUSTOM_MAX - IDM_CHAR_CUSTOM_BASE + 1)
            .enumerate()
        {
            let full_id = format!("custom:{}", custom.id);
            add_item(
                MF_STRING
                    | if character == full_id {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
                IDM_CHAR_CUSTOM_BASE + idx,
                &custom.name,
            );
        }
        unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) };
        add_item(MF_STRING, IDM_OPEN_BUBBLE, "会話を開く...");
        add_item(MF_STRING, IDM_OPEN_TOOLS, "ツールを開く...");
        add_item(MF_STRING, IDM_OPEN_SETTINGS, "設定を開く...");
        if has_url {
            add_item(MF_STRING, IDM_OPEN_WEBVIEW, "操舵室を開く (WebView)");
            add_item(MF_STRING, IDM_OPEN_BROWSER, "操舵室をブラウザで開く");
        }
        unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) };
        add_item(MF_STRING, IDM_EXIT, "終了");

        let mut pt: POINT = unsafe { zeroed() };
        unsafe {
            GetCursorPos(&mut pt);
            SetForegroundWindow(hwnd);
            TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                hwnd,
                null(),
            );
            DestroyMenu(menu);
        }
    }

    fn apply_native_prefs_to_portrait(prefs: &crate::windows_native_ui::NativePreferences) {
        let info = PORTRAIT_STATE.with(|cell| {
            let guard = cell.borrow();
            guard
                .as_ref()
                .map(|st| (st.hwnd, st.character.clone(), st.character_size, st.topmost))
        });
        let Some((hwnd, cur_char, cur_size, cur_topmost)) = info else {
            return;
        };
        PORTRAIT_STATE.with(|cell| {
            if let Some(st) = cell.borrow_mut().as_mut() {
                st.idle_floating = prefs.idle_floating;
                st.hide_on_fullscreen = prefs.hide_on_fullscreen;
                st.reduced_motion = prefs.effective_reduced_motion();
                st.icon_rotation = prefs.icon_rotation;
                let should_show = prefs.enabled && prefs.mode != "tray";
                if st.visible != should_show {
                    st.visible = should_show;
                    unsafe {
                        ShowWindow(
                            hwnd,
                            if should_show {
                                windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNOACTIVATE
                            } else {
                                SW_HIDE
                            },
                        );
                    }
                }
            }
        });
        let next_top = prefs.window_layer == "front";
        if next_top != cur_topmost {
            PORTRAIT_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    st.topmost = next_top;
                }
            });
            unsafe {
                SetWindowPos(
                    hwnd,
                    if next_top {
                        HWND_TOPMOST
                    } else {
                        HWND_NOTOPMOST
                    },
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        if (prefs.character_id != cur_char || prefs.character_size != cur_size)
            && let Some((w, h, bgra)) = unsafe {
                render_layered_portrait_sized(
                    hwnd,
                    &prefs.character_id,
                    prefs.character_size,
                    false,
                )
            }
        {
            let new_icon = unsafe { create_tray_icon(&prefs.character_id) };
            PORTRAIT_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    st.character = prefs.character_id.clone();
                    st.character_size = prefs.character_size;
                    st.width = w;
                    st.height = h;
                    st.base_bgra = bgra;
                    st.talk_bgra =
                        load_talk_variant_bgra(&st.character, h.max(1) as u32, &st.base_bgra);
                    st.blink_bgra =
                        load_blink_variant_bgra(&st.character, h.max(1) as u32, &st.base_bgra);
                    st.bounce_start = Some(std::time::Instant::now());
                    if !new_icon.is_null() {
                        unsafe { set_tray_icon(hwnd, new_icon, true) };
                        if !st.tray_icon.is_null() {
                            unsafe { DestroyIcon(st.tray_icon) };
                        }
                        st.tray_icon = new_icon;
                    }
                }
            });
            crate::windows_native_ui::on_portrait_moved();
        }
    }

    unsafe extern "system" fn portrait_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_LBUTTONDOWN => {
                let mut cursor: POINT = unsafe { zeroed() };
                let mut rect: RECT = unsafe { zeroed() };
                unsafe {
                    GetCursorPos(&mut cursor);
                    GetWindowRect(hwnd, &mut rect);
                    SetCapture(hwnd);
                }
                PORTRAIT_STATE.with(|cell| {
                    if let Some(st) = cell.borrow_mut().as_mut() {
                        st.dragging = true;
                        st.drag_moved = false;
                        st.drag_start_cursor = cursor;
                        st.drag_start_win = POINT {
                            x: rect.left,
                            y: rect.top,
                        };
                    }
                });
                0
            }
            WM_MOUSEMOVE => {
                let move_target = PORTRAIT_STATE.with(|cell| {
                    let mut guard = cell.borrow_mut();
                    let st = guard.as_mut()?;
                    if !st.dragging {
                        return None;
                    }
                    let mut cursor: POINT = unsafe { zeroed() };
                    unsafe { GetCursorPos(&mut cursor) };
                    let dx = cursor.x - st.drag_start_cursor.x;
                    let dy = cursor.y - st.drag_start_cursor.y;
                    if !st.drag_moved && dx.abs() < 4 && dy.abs() < 4 {
                        return None;
                    }
                    st.drag_moved = true;
                    Some((st.drag_start_win.x + dx, st.drag_start_win.y + dy))
                });
                if let Some((nx, ny)) = move_target {
                    unsafe {
                        SetWindowPos(
                            hwnd,
                            null_mut(),
                            nx,
                            ny,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                    crate::windows_native_ui::on_portrait_moved();
                }
                0
            }
            WM_LBUTTONUP => {
                let (was_click, was_moved) = PORTRAIT_STATE.with(|cell| {
                    let mut guard = cell.borrow_mut();
                    if let Some(st) = guard.as_mut() {
                        let click = st.dragging && !st.drag_moved;
                        let moved = st.dragging && st.drag_moved;
                        st.dragging = false;
                        st.drag_moved = false;
                        (click, moved)
                    } else {
                        (false, false)
                    }
                });
                unsafe { ReleaseCapture() };
                if was_moved {
                    let mut wr: RECT = unsafe { zeroed() };
                    if unsafe { GetWindowRect(hwnd, &mut wr) } != 0 {
                        crate::windows_native_ui::save_portrait_position(wr.left, wr.top);
                    }
                    record_portrait_anchor(hwnd);
                }
                if was_click {
                    PORTRAIT_STATE.with(|cell| {
                        if let Some(st) = cell.borrow_mut().as_mut() {
                            st.bounce_start = Some(std::time::Instant::now());
                        }
                    });
                    tick_portrait_animation(hwnd);
                    crate::windows_native_ui::toggle_bubble_window();
                }
                0
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                reconcile_portrait_display(hwnd, false);
                unsafe {
                    SetTimer(hwnd, TIMER_DISPLAY_RECONCILE_ID, 500, None);
                }
                0
            }
            WM_SETTINGCHANGE => {
                if wparam == SPI_SETWORKAREA as usize {
                    reconcile_portrait_display(hwnd, false);
                    unsafe {
                        SetTimer(hwnd, TIMER_DISPLAY_RECONCILE_ID, 500, None);
                    }
                }
                0
            }
            WM_TIMER => {
                if wparam == TIMER_ANIM_ID {
                    tick_portrait_animation(hwnd);
                } else if wparam == TIMER_LIVE_SYNC_ID {
                    reconcile_portrait_display(hwnd, true);
                    crate::windows_native_ui::trigger_live_sync_async();
                    crate::windows_native_ui::check_due_local_reminders();
                } else if wparam == TIMER_DISPLAY_RECONCILE_ID {
                    unsafe { KillTimer(hwnd, TIMER_DISPLAY_RECONCILE_ID) };
                    reconcile_portrait_display(hwnd, false);
                }
                0
            }
            msg if msg == crate::windows_native_ui::WM_LIVE_SYNC => {
                crate::windows_native_ui::handle_live_sync_message();
                0
            }
            WM_CAPTURECHANGED => {
                PORTRAIT_STATE.with(|cell| {
                    if let Some(st) = cell.borrow_mut().as_mut() {
                        st.dragging = false;
                        st.drag_moved = false;
                    }
                });
                0
            }
            WM_RBUTTONUP | WM_CONTEXTMENU => unsafe {
                show_context_menu(hwnd);
                0
            },
            WM_TRAY => {
                let ev = (lparam as u32) & 0xFFFF;
                if ev == WM_RBUTTONUP {
                    unsafe { show_context_menu(hwnd) };
                } else if ev == WM_LBUTTONDBLCLK || ev == WM_LBUTTONUP {
                    crate::windows_native_ui::open_bubble_window();
                }
                0
            }
            WM_COMMAND => {
                let id = wparam & 0xFFFF;
                match id {
                    IDM_TOGGLE_VISIBILITY => {
                        let next = PORTRAIT_STATE.with(|cell| {
                            cell.borrow_mut().as_mut().map(|st| {
                                st.visible = !st.visible;
                                st.visible
                            })
                        });
                        if let Some(vis) = next {
                            unsafe { ShowWindow(hwnd, if vis { SW_SHOW } else { SW_HIDE }) };
                        }
                    }
                    IDM_TOGGLE_TOPMOST => {
                        let next = PORTRAIT_STATE.with(|cell| {
                            cell.borrow_mut().as_mut().map(|st| {
                                st.topmost = !st.topmost;
                                st.topmost
                            })
                        });
                        if let Some(top) = next {
                            unsafe {
                                SetWindowPos(
                                    hwnd,
                                    if top { HWND_TOPMOST } else { HWND_NOTOPMOST },
                                    0,
                                    0,
                                    0,
                                    0,
                                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                                );
                            }
                            crate::windows_native_ui::sync_topmost_from_tray(top);
                        }
                    }
                    IDM_RESET_POS => {
                        let (w, h) = PORTRAIT_STATE.with(|cell| {
                            cell.borrow()
                                .as_ref()
                                .map(|st| (st.width, st.height))
                                .unwrap_or((240, 240))
                        });
                        let (x, y) = bottom_right_pos(w, h);
                        unsafe {
                            SetWindowPos(hwnd, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
                        }
                        crate::windows_native_ui::save_portrait_position(x, y);
                        record_portrait_anchor(hwnd);
                        crate::windows_native_ui::on_portrait_moved();
                    }
                    IDM_CHAR_FEMALE
                    | IDM_CHAR_MALE
                    | IDM_CHAR_ROBOT
                    | IDM_CHAR_SODA_ICON
                    | IDM_CHAR_CUSTOM_BASE..=IDM_CHAR_CUSTOM_MAX => {
                        let next_char_owned: String = match id {
                            IDM_CHAR_MALE => "captain-male".to_owned(),
                            IDM_CHAR_ROBOT => "captain-robot".to_owned(),
                            IDM_CHAR_SODA_ICON => "sodashitsu-icon".to_owned(),
                            IDM_CHAR_FEMALE => "captain-female".to_owned(),
                            custom_cmd => {
                                let idx = custom_cmd - IDM_CHAR_CUSTOM_BASE;
                                match crate::windows_native_ui::list_custom_characters().get(idx) {
                                    Some(c) => format!("custom:{}", c.id),
                                    None => "captain-female".to_owned(),
                                }
                            }
                        };
                        let next_char = next_char_owned.as_str();
                        if let Some((w, h, bgra)) =
                            unsafe { render_layered_portrait(hwnd, next_char, false) }
                        {
                            let new_icon = unsafe { create_tray_icon(next_char) };
                            PORTRAIT_STATE.with(|cell| {
                                if let Some(st) = cell.borrow_mut().as_mut() {
                                    st.character = next_char.to_owned();
                                    st.width = w;
                                    st.height = h;
                                    st.base_bgra = bgra;
                                    st.talk_bgra = load_talk_variant_bgra(
                                        &st.character,
                                        h.max(1) as u32,
                                        &st.base_bgra,
                                    );
                                    st.blink_bgra = load_blink_variant_bgra(
                                        &st.character,
                                        h.max(1) as u32,
                                        &st.base_bgra,
                                    );
                                    st.bounce_start = Some(std::time::Instant::now());
                                    if !new_icon.is_null() {
                                        unsafe { set_tray_icon(hwnd, new_icon, true) };
                                        if !st.tray_icon.is_null() {
                                            unsafe { DestroyIcon(st.tray_icon) };
                                        }
                                        st.tray_icon = new_icon;
                                    }
                                }
                            });
                            crate::windows_native_ui::sync_character_from_tray(next_char);
                            crate::windows_native_ui::on_portrait_moved();
                        }
                    }
                    IDM_OPEN_BUBBLE => {
                        crate::windows_native_ui::open_bubble_window();
                    }
                    IDM_OPEN_TOOLS => {
                        crate::windows_native_ui::open_tools_window();
                    }
                    IDM_OPEN_SETTINGS => {
                        crate::windows_native_ui::open_settings_window();
                    }
                    IDM_OPEN_WEBVIEW => {
                        let url = PORTRAIT_STATE.with(|cell| {
                            cell.borrow().as_ref().and_then(|st| st.server_url.clone())
                        });
                        if let Some(url) = url {
                            crate::windows_native_ui::open_sodashitsu_webview_or_browser(&url);
                        }
                    }
                    IDM_OPEN_BROWSER => {
                        let url = PORTRAIT_STATE.with(|cell| {
                            cell.borrow().as_ref().and_then(|st| st.server_url.clone())
                        });
                        if let Some(url) = url {
                            let open_w = to_wide("open");
                            let url_w = to_wide(&url);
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
                    }
                    IDM_EXIT => {
                        crate::windows_native_ui::shutdown_all_windows();
                        unsafe {
                            PostMessageW(hwnd, WM_CLOSE, 0, 0);
                        }
                    }
                    _ => {}
                }
                0
            }
            WM_CLOSE => unsafe {
                DestroyWindow(hwnd);
                0
            },
            WM_DESTROY => {
                unsafe {
                    KillTimer(hwnd, TIMER_ANIM_ID);
                    KillTimer(hwnd, TIMER_LIVE_SYNC_ID);
                    KillTimer(hwnd, TIMER_DISPLAY_RECONCILE_ID);
                }
                crate::windows_native_ui::shutdown_all_windows();
                unsafe { remove_tray_icon(hwnd) };
                PORTRAIT_STATE.with(|cell| {
                    if let Some(st) = cell.borrow_mut().take()
                        && !st.tray_icon.is_null()
                    {
                        unsafe { DestroyIcon(st.tray_icon) };
                    }
                });
                unsafe { PostQuitMessage(0) };
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    pub fn show_portrait_tray(
        character: &str,
        always_on_top: bool,
        server_url: Option<&str>,
    ) -> Result<(), AssistantError> {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        let class_name = to_wide(&format!("SodaPortraitWin_{}", std::process::id()));
        let title_wide = to_wide(TITLE_PORTRAIT);
        unsafe {
            let hinstance = GetModuleHandleW(null());
            let mut wc: WNDCLASSW = zeroed();
            wc.lpfnWndProc = Some(portrait_wnd_proc);
            wc.hInstance = hinstance;
            wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            wc.lpszClassName = class_name.as_ptr();
            if RegisterClassW(&wc) == 0 {
                return Err(AssistantError::Failed("RegisterClassW failed".into()));
            }
            const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
            let ex_style = WS_EX_LAYERED
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | if always_on_top { WS_EX_TOPMOST } else { 0 };
            let hwnd = CreateWindowExW(
                ex_style,
                class_name.as_ptr(),
                title_wide.as_ptr(),
                WS_POPUP,
                0,
                0,
                240,
                240,
                null_mut(),
                null_mut(),
                hinstance,
                null(),
            );
            if hwnd.is_null() {
                return Err(AssistantError::Failed("CreateWindowExW failed".into()));
            }
            let saved = crate::windows_native_ui::load_native_preferences(server_url);
            let initial_char = if character != "default" && !character.is_empty() {
                character.to_owned()
            } else {
                saved.character_id.clone()
            };
            let initial_topmost =
                saved.window_layer == "front" || (saved.window_layer.is_empty() && always_on_top);
            let (w, h, base_bgra) =
                render_layered_portrait_sized(hwnd, &initial_char, saved.character_size, true)
                    .unwrap_or_else(|| (240, 240, Vec::new()));
            if let Some((sx, sy)) = saved.portrait_pos {
                let mut mi: windows_sys::Win32::Graphics::Gdi::MONITORINFO = zeroed();
                mi.cbSize =
                    std::mem::size_of::<windows_sys::Win32::Graphics::Gdi::MONITORINFO>() as u32;
                let mon = windows_sys::Win32::Graphics::Gdi::MonitorFromPoint(
                    POINT { x: sx, y: sy },
                    windows_sys::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST,
                );
                let (cx, cy) = if !mon.is_null()
                    && windows_sys::Win32::Graphics::Gdi::GetMonitorInfoW(mon, &mut mi) != 0
                {
                    let work = mi.rcWork;
                    (
                        sx.clamp(work.left, (work.right - w).max(work.left)),
                        sy.clamp(work.top, (work.bottom - h).max(work.top)),
                    )
                } else {
                    (sx, sy)
                };
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    cx,
                    cy,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            let tray_icon = create_tray_icon(&initial_char);
            set_tray_icon(hwnd, tray_icon, false);
            let talk_bgra = load_talk_variant_bgra(&initial_char, h.max(1) as u32, &base_bgra);
            let blink_bgra = load_blink_variant_bgra(&initial_char, h.max(1) as u32, &base_bgra);
            PORTRAIT_STATE.with(|cell| {
                *cell.borrow_mut() = Some(PortraitState {
                    hwnd,
                    character: initial_char.clone(),
                    character_size: saved.character_size,
                    idle_floating: saved.idle_floating,
                    hide_on_fullscreen: saved.hide_on_fullscreen,
                    reduced_motion: saved.effective_reduced_motion(),
                    icon_rotation: saved.icon_rotation,
                    smooth_sx: 1.0,
                    smooth_sy: 1.0,
                    smooth_ty: 0.0,
                    topmost: initial_topmost,
                    visible: saved.enabled && saved.mode != "tray",
                    width: w,
                    height: h,
                    base_bgra,
                    talk_bgra,
                    blink_bgra,
                    anim_start: std::time::Instant::now(),
                    bounce_start: None,
                    server_url: server_url.map(ToOwned::to_owned),
                    tray_icon,
                    dragging: false,
                    drag_moved: false,
                    drag_start_cursor: POINT { x: 0, y: 0 },
                    drag_start_win: POINT { x: 0, y: 0 },
                    last_work_area: None,
                    rel_anchor: None,
                    last_dpi: windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd),
                });
            });
            record_portrait_anchor(hwnd);
            crate::windows_native_ui::init_ui_manager(
                hwnd,
                &initial_char,
                initial_topmost,
                server_url,
                apply_native_prefs_to_portrait,
            );
            if saved.enabled && saved.mode != "tray" {
                ShowWindow(
                    hwnd,
                    windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNOACTIVATE,
                );
            }
            SetTimer(hwnd, TIMER_ANIM_ID, 40, None);
            SetTimer(hwnd, TIMER_LIVE_SYNC_ID, 5000, None);
            crate::windows_native_ui::trigger_live_sync_async();
            crate::windows_native_ui::start_sse_listener();
            let mut msg: MSG = zeroed();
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

    unsafe extern "system" fn settings_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_COMMAND => {
                let id = wparam & 0xFFFF;
                if id == IDC_BTN_SAVE {
                    SETTINGS_STATE.with(|cell| {
                        if let Some(st) = cell.borrow_mut().as_mut() {
                            let top = unsafe { SendMessageW(st.chk_topmost, BM_GETCHECK, 0, 0) }
                                as usize
                                == BST_CHECKED;
                            let tray = unsafe { SendMessageW(st.chk_tray, BM_GETCHECK, 0, 0) }
                                as usize
                                == BST_CHECKED;
                            st.settings.window_layer = if top {
                                "always_on_top".into()
                            } else {
                                "normal".into()
                            };
                            st.settings.tray_enabled = tray;
                            let _ = save_settings(&st.path, &st.settings, st.is_default_path);
                        }
                    });
                    unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
                    return 0;
                }
                if id == IDC_BTN_CLOSE {
                    unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
                    return 0;
                }
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WM_CLOSE => unsafe {
                DestroyWindow(hwnd);
                0
            },
            WM_DESTROY => {
                SETTINGS_STATE.with(|cell| {
                    cell.borrow_mut().take();
                });
                unsafe { PostQuitMessage(0) };
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn run_standalone_native_ui(
        topmost: bool,
        server_url: Option<&str>,
        open_fn: fn(),
    ) -> Result<(), AssistantError> {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        fn noop(_: &crate::windows_native_ui::NativePreferences) {}
        crate::windows_native_ui::init_ui_manager(null_mut(), "default", topmost, server_url, noop);
        open_fn();
        unsafe {
            let mut msg: MSG = zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        Ok(())
    }

    pub fn show_settings_window(
        _path: &Path,
        _is_default_path: bool,
        settings: &DesktopSettings,
        server_url: Option<&str>,
    ) -> Result<(), AssistantError> {
        let topmost = settings.window_layer == "always_on_top";
        run_standalone_native_ui(
            topmost,
            server_url,
            crate::windows_native_ui::open_settings_window,
        )
    }

    pub fn show_bubble_window(
        topmost: bool,
        server_url: Option<&str>,
        _anchor: Option<(i32, i32, i32, i32)>,
    ) -> Result<(), AssistantError> {
        run_standalone_native_ui(
            topmost,
            server_url,
            crate::windows_native_ui::open_bubble_window,
        )
    }

    pub fn show_tools_window(
        topmost: bool,
        server_url: Option<&str>,
    ) -> Result<(), AssistantError> {
        run_standalone_native_ui(
            topmost,
            server_url,
            crate::windows_native_ui::open_tools_window,
        )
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

    pub fn show_portrait_tray(
        character: &str,
        always_on_top: bool,
        _server_url: Option<&str>,
    ) -> Result<(), AssistantError> {
        let body = format!(
            "立ち絵キャラクター: {character}\n最前面表示: {}",
            if always_on_top { "有効" } else { "通常" }
        );
        show_window(TITLE_PORTRAIT, &body, always_on_top)
    }

    pub fn show_settings_window(
        _path: &Path,
        _is_default_path: bool,
        settings: &DesktopSettings,
        _server_url: Option<&str>,
    ) -> Result<(), AssistantError> {
        let topmost = settings.window_layer == "always_on_top";
        let body = format!(
            "テーマ: {}\n窓レイヤー: {}\nトレイ常駐設定: {}",
            settings.theme,
            settings.window_layer,
            if settings.tray_enabled {
                "有効"
            } else {
                "無効"
            }
        );
        show_window(TITLE_SETTINGS, &body, topmost)
    }

    pub fn show_bubble_window(
        _topmost: bool,
        _server_url: Option<&str>,
        _anchor: Option<(i32, i32, i32, i32)>,
    ) -> Result<(), AssistantError> {
        Err(AssistantError::Failed(
            "native assistant bubble requires Windows".into(),
        ))
    }

    pub fn show_tools_window(
        _topmost: bool,
        _server_url: Option<&str>,
    ) -> Result<(), AssistantError> {
        Err(AssistantError::Failed(
            "native assistant tools require Windows".into(),
        ))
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

    pub fn show_portrait_tray(
        _character: &str,
        _always_on_top: bool,
        _server_url: Option<&str>,
    ) -> Result<(), AssistantError> {
        Err(AssistantError::Failed(
            "native assistant window requires Windows or macOS".into(),
        ))
    }

    pub fn show_settings_window(
        _path: &Path,
        _is_default_path: bool,
        _settings: &DesktopSettings,
        _server_url: Option<&str>,
    ) -> Result<(), AssistantError> {
        Err(AssistantError::Failed(
            "native assistant window requires Windows or macOS".into(),
        ))
    }

    pub fn show_bubble_window(
        _topmost: bool,
        _server_url: Option<&str>,
        _anchor: Option<(i32, i32, i32, i32)>,
    ) -> Result<(), AssistantError> {
        Err(AssistantError::Failed(
            "native assistant bubble requires Windows".into(),
        ))
    }

    pub fn show_tools_window(
        _topmost: bool,
        _server_url: Option<&str>,
    ) -> Result<(), AssistantError> {
        Err(AssistantError::Failed(
            "native assistant tools require Windows".into(),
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
            url,
        } => match win_gui::show_portrait_tray(&character, always_on_top, url.as_deref()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => emit_error(&err),
        },
        CliCommand::Bubble {
            url,
            always_on_top,
            anchor,
        } => match win_gui::show_bubble_window(always_on_top, url.as_deref(), anchor) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => emit_error(&err),
        },
        CliCommand::Tools { url, always_on_top } => {
            match win_gui::show_tools_window(always_on_top, url.as_deref()) {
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
            #[cfg(target_os = "windows")]
            {
                match crate::windows_terminal_ui::run_terminal_window_blocking(
                    url, session, workspace, pane, run,
                ) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(err) => emit_error(&err),
                }
            }
            #[cfg(not(target_os = "windows"))]
            {
                let body = format!(
                    "ネイティブエージェント端末\nワークスペース: {workspace}\nペイン: {pane}\n実行 ID: {run}\n状態: {state_str}"
                );
                match win_gui::show_window(TITLE_TERMINAL, &body, false) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(err) => emit_error(&err),
                }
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
            url,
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
            match win_gui::show_settings_window(&path, is_default_path, &current, url.as_deref()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => emit_error(&err),
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

pub(crate) fn relative_anchor_in_work_area(
    pos: (i32, i32),
    size: (i32, i32),
    area: WorkArea,
) -> (f64, f64) {
    let avail_w = (area.right - area.left - size.0).max(0);
    let avail_h = (area.bottom - area.top - size.1).max(0);
    let rx = if avail_w > 0 {
        ((pos.0 - area.left) as f64 / avail_w as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let ry = if avail_h > 0 {
        ((pos.1 - area.top) as f64 / avail_h as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (rx, ry)
}

pub(crate) fn clamp_pos_to_work_area(
    pos: (i32, i32),
    size: (i32, i32),
    area: WorkArea,
) -> (i32, i32) {
    let max_x = (area.right - size.0).max(area.left);
    let max_y = (area.bottom - size.1).max(area.top);
    (pos.0.clamp(area.left, max_x), pos.1.clamp(area.top, max_y))
}

pub(crate) fn reconcile_position(
    cur_pos: (i32, i32),
    size: (i32, i32),
    prev_area: Option<WorkArea>,
    anchor: Option<(f64, f64)>,
    new_area: WorkArea,
) -> (i32, i32) {
    if let (Some(prev), Some((rx, ry))) = (prev_area, anchor)
        && prev != new_area
    {
        let avail_w = (new_area.right - new_area.left - size.0).max(0);
        let avail_h = (new_area.bottom - new_area.top - size.1).max(0);
        let nx = new_area.left + (rx.clamp(0.0, 1.0) * avail_w as f64).round() as i32;
        let ny = new_area.top + (ry.clamp(0.0, 1.0) * avail_h as f64).round() as i32;
        return clamp_pos_to_work_area((nx, ny), size, new_area);
    }
    clamp_pos_to_work_area(cur_pos, size, new_area)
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

    #[test]
    fn reconcile_position_preserves_anchor_across_display_unplug_and_resolution_change() {
        let size = (220, 220);
        // 1. Portrait at bottom-right of 2560x1440 external monitor to the right of 1920x1080 internal
        let ext_right = WorkArea {
            left: 1920,
            top: 0,
            right: 4480,
            bottom: 1400,
        };
        let internal = WorkArea {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        let pos_on_ext = (4480 - 220 - 16, 1400 - 220 - 8);
        let anchor = relative_anchor_in_work_area(pos_on_ext, size, ext_right);
        let moved = reconcile_position(pos_on_ext, size, Some(ext_right), Some(anchor), internal);
        assert!(moved.0 >= internal.left && moved.0 + size.0 <= internal.right);
        assert!(moved.1 >= internal.top && moved.1 + size.1 <= internal.bottom);
        // Still near bottom-right of internal display
        assert!(moved.0 > internal.right - size.0 - 32);
        assert!(moved.1 > internal.bottom - size.1 - 32);

        // 2. External monitor to the LEFT (-2560..0) unplugged -> preserves bottom-right on internal
        let ext_left = WorkArea {
            left: -2560,
            top: 0,
            right: 0,
            bottom: 1400,
        };
        let pos_on_left = (-220 - 16, 1400 - 220 - 8);
        let anchor_left = relative_anchor_in_work_area(pos_on_left, size, ext_left);
        let moved_left = reconcile_position(
            pos_on_left,
            size,
            Some(ext_left),
            Some(anchor_left),
            internal,
        );
        assert!(moved_left.0 > internal.right - size.0 - 32);
        assert!(moved_left.1 > internal.bottom - size.1 - 32);

        // 3. Resolution shrunk from 2560x1440 to 1280x720
        let small = WorkArea {
            left: 0,
            top: 0,
            right: 1280,
            bottom: 680,
        };
        let moved_small = reconcile_position(moved, size, Some(internal), Some(anchor), small);
        assert!(moved_small.0 >= small.left && moved_small.0 + size.0 <= small.right);
        assert!(moved_small.1 >= small.top && moved_small.1 + size.1 <= small.bottom);

        // 4. Unchanged work area with valid position -> no movement
        let steady = reconcile_position((500, 300), size, Some(internal), Some((0.2, 0.2)), internal);
        assert_eq!(steady, (500, 300));

        // 5. Unchanged work area but out-of-bounds -> clamped cleanly
        let clamped = reconcile_position((3000, 2000), size, Some(internal), None, internal);
        assert_eq!(clamped, (1920 - 220, 1040 - 220));
    }
}
