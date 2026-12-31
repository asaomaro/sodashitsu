//! Pure Win32 native UI for Sodashitsu Desktop Assistant (zero WebView2 / Chromium).
//!
//! Renders the exact TypeScript assistant design (dark navy + gold rounded cards,
//! speech-bubble tail above the portrait, collapsible sections, native Japanese IME
//! input overlay, settings, and tools) inside a single lightweight Windows process
//! using per-pixel alpha `UpdateLayeredWindow` + Win32 `DrawTextW` + native `EDIT`.
#![cfg(target_os = "windows")]

use crate::windows_assistant::AssistantError;
use crate::windows_voice::{ExternalSpeaker, VoiceChoices, VoiceSource};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    ffi::OsStr,
    fs,
    mem::zeroed,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::Command,
    ptr::{null, null_mut},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
    Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER,
        BLENDFUNCTION, BitBlt, CLIP_DEFAULT_PRECIS, CreateBitmap, CreateCompatibleBitmap,
        CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET,
        DIB_RGB_COLORS, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
        DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, DeleteDC, DeleteObject, DrawTextW, FF_SWISS,
        FW_NORMAL, FW_SEMIBOLD, GetDC, GetDIBits, HBRUSH, HDC, HFONT, OUT_DEFAULT_PRECIS,
        ReleaseDC, SRCCOPY, SelectObject, SetBkColor, SetBkMode, SetTextColor, TRANSPARENT,
    },
    System::{Com::CoTaskMemFree, LibraryLoader::GetModuleHandleW},
    UI::{
        Controls::Dialogs::{
            GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST, OPENFILENAMEW,
        },
        Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, SetFocus},
        Shell::{
            BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW,
            SHGetPathFromIDListW, ShellExecuteW,
        },
        WindowsAndMessaging::{
            CreateIconIndirect, CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos,
            GetSystemMetrics, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, HICON,
            HWND_NOTOPMOST, HWND_TOPMOST, ICON_BIG, ICON_SMALL, ICONINFO, IDC_ARROW, IDC_HAND,
            IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, IsWindow, IsWindowVisible,
            LoadCursorW, PostMessageW, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA,
            SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOMOVE,
            SWP_NOSIZE, SWP_NOZORDER, SendMessageW, SetCursor, SetForegroundWindow, SetWindowPos,
            SetWindowTextW, ShowWindow, SystemParametersInfoW, ULW_ALPHA, UpdateLayeredWindow,
            WM_CAPTURECHANGED, WM_CLOSE, WM_CTLCOLOREDIT, WM_DESTROY, WM_LBUTTONDOWN, WM_LBUTTONUP,
            WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_SETFONT, WM_SETICON, WNDCLASSW, WS_CHILD,
            WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};

const ES_MULTILINE: u32 = 0x0004;
const ES_AUTOVSCROLL: u32 = 0x0040;
const ES_WANTRETURN: u32 = 0x1000;

const CLASS_BUBBLE: &str = "SodashitsuNative_Bubble";
const CLASS_BUBBLE_EDIT_HOST: &str = "SodashitsuNative_BubbleEditHost";
const CLASS_SETTINGS: &str = "SodashitsuNative_Settings";
const CLASS_TOOLS: &str = "SodashitsuNative_Tools";
const CLASS_NOTICE: &str = "SodashitsuNative_Notice";

pub const WM_LIVE_SYNC: u32 = 0x8000 + 20;
const WM_SPEAKERS_READY: u32 = 0x8000 + 21;
const WM_TEST_VOICE_DONE: u32 = 0x8000 + 22;
const VOICE_TEST_PENDING: &str = "テスト音声の再生を要求しました。";
static VOICE_TEST_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

const PNG_FEMALE: &[u8] = include_bytes!("../assets/captain-female.png");
const PNG_MALE: &[u8] = include_bytes!("../assets/captain-male.png");
const PNG_ROBOT: &[u8] = include_bytes!("../assets/captain-robot.png");

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

/// Color palette matching `assets/ui/style.css` dark and light themes.
#[derive(Clone, Copy)]
struct Theme {
    bg: [u8; 4],
    fg: [u8; 4],
    input: [u8; 4],
    surface: [u8; 4],
    muted_surface: [u8; 4],
    user_bubble: [u8; 4],
    border: [u8; 4],
    gold: [u8; 4],
    line: [u8; 4],
    button_bg: [u8; 4],
    button_fg: [u8; 4],
    strong_surface: [u8; 4],
    close_hover: [u8; 4],
}

impl Theme {
    fn dark() -> Self {
        Self {
            bg: [0x17, 0x24, 0x38, 0xFF],
            fg: [0xED, 0xF3, 0xFA, 0xFF],
            input: [0x23, 0x36, 0x4D, 0xFF],
            surface: [0x26, 0x3C, 0x56, 0xFF],
            muted_surface: [0x1E, 0x30, 0x47, 0xFF],
            user_bubble: [0x3D, 0x46, 0x57, 0xFF],
            border: [0x86, 0x9B, 0xB4, 0xFF],
            gold: [0xE5, 0xBE, 0x61, 0xFF],
            line: [0x52, 0x69, 0x82, 0xFF],
            button_bg: [0xC9, 0xA6, 0x4F, 0xFF],
            button_fg: [0x14, 0x21, 0x36, 0xFF],
            strong_surface: [0x35, 0x4B, 0x65, 0xFF],
            close_hover: [0x6E, 0x26, 0x30, 0xFF],
        }
    }

    fn light() -> Self {
        Self {
            bg: [0xF8, 0xF5, 0xEC, 0xFF],
            fg: [0x17, 0x24, 0x38, 0xFF],
            input: [0xFF, 0xFD, 0xF8, 0xFF],
            surface: [0xEE, 0xE6, 0xD4, 0xFF],
            muted_surface: [0xF4, 0xED, 0xDC, 0xFF],
            user_bubble: [0xE5, 0xDC, 0xC6, 0xFF],
            border: [0x9A, 0x8D, 0x6F, 0xFF],
            gold: [0x86, 0x62, 0x0F, 0xFF],
            line: [0xB9, 0xA9, 0x85, 0xFF],
            button_bg: [0xC9, 0xA6, 0x4F, 0xFF],
            button_fg: [0x14, 0x21, 0x36, 0xFF],
            strong_surface: [0xE5, 0xDC, 0xC6, 0xFF],
            close_hover: [0x6E, 0x26, 0x30, 0xFF],
        }
    }

    fn for_mode(mode: &str) -> Self {
        match mode {
            "light" => Self::light(),
            "system" => {
                if os_prefers_light_theme() {
                    Self::light()
                } else {
                    Self::dark()
                }
            }
            _ => Self::dark(),
        }
    }

    fn for_prefs(prefs: &NativePreferences) -> Self {
        let base = Self::for_mode(&prefs.appearance);
        match prefs.color_theme.as_str() {
            "catppuccin-mocha" => Self {
                bg: [0x1E, 0x1E, 0x2E, 0xFF],
                fg: [0xCD, 0xD6, 0xF4, 0xFF],
                input: [0x31, 0x32, 0x44, 0xFF],
                surface: [0x26, 0x26, 0x3A, 0xFF],
                muted_surface: [0x18, 0x18, 0x25, 0xFF],
                user_bubble: [0x45, 0x47, 0x5A, 0xFF],
                border: [0x7F, 0x84, 0x9C, 0xFF],
                gold: [0xF9, 0xE2, 0xAF, 0xFF],
                line: [0x58, 0x5B, 0x70, 0xFF],
                button_bg: [0x89, 0xB4, 0xFA, 0xFF],
                button_fg: [0x1E, 0x1E, 0x2E, 0xFF],
                strong_surface: [0x31, 0x32, 0x44, 0xFF],
                close_hover: [0xF3, 0x8B, 0xA8, 0xFF],
            },
            "catppuccin-latte" => Self {
                bg: [0xEF, 0xF1, 0xF5, 0xFF],
                fg: [0x4C, 0x4F, 0x69, 0xFF],
                input: [0xFF, 0xFF, 0xFF, 0xFF],
                surface: [0xE6, 0xE9, 0xEF, 0xFF],
                muted_surface: [0xDC, 0xE0, 0xE8, 0xFF],
                user_bubble: [0xCC, 0xD0, 0xDA, 0xFF],
                border: [0x8C, 0x8F, 0xA1, 0xFF],
                gold: [0x1E, 0x66, 0xF5, 0xFF],
                line: [0xBC, 0xC0, 0xCC, 0xFF],
                button_bg: [0x1E, 0x66, 0xF5, 0xFF],
                button_fg: [0xFF, 0xFF, 0xFF, 0xFF],
                strong_surface: [0xCC, 0xD0, 0xDA, 0xFF],
                close_hover: [0xD2, 0x0F, 0x39, 0xFF],
            },
            "tokyo-night" => Self {
                bg: [0x1A, 0x1B, 0x26, 0xFF],
                fg: [0xC0, 0xCA, 0xF5, 0xFF],
                input: [0x24, 0x28, 0x3B, 0xFF],
                surface: [0x24, 0x28, 0x3B, 0xFF],
                muted_surface: [0x16, 0x16, 0x1E, 0xFF],
                user_bubble: [0x41, 0x48, 0x68, 0xFF],
                border: [0x56, 0x5F, 0x89, 0xFF],
                gold: [0x7A, 0xA2, 0xF7, 0xFF],
                line: [0x41, 0x48, 0x68, 0xFF],
                button_bg: [0x7A, 0xA2, 0xF7, 0xFF],
                button_fg: [0x1A, 0x1B, 0x26, 0xFF],
                strong_surface: [0x29, 0x2E, 0x42, 0xFF],
                close_hover: [0xF7, 0x76, 0x8E, 0xFF],
            },
            "tokyo-night-day" => Self {
                bg: [0xE1, 0xE2, 0xE7, 0xFF],
                fg: [0x37, 0x60, 0xBF, 0xFF],
                input: [0xF5, 0xF6, 0xFA, 0xFF],
                surface: [0xD5, 0xD6, 0xDB, 0xFF],
                muted_surface: [0xE9, 0xE9, 0xED, 0xFF],
                user_bubble: [0xC4, 0xC8, 0xDA, 0xFF],
                border: [0x84, 0x8C, 0xB5, 0xFF],
                gold: [0x2E, 0x7D, 0xE9, 0xFF],
                line: [0xA8, 0xAE, 0xCB, 0xFF],
                button_bg: [0x2E, 0x7D, 0xE9, 0xFF],
                button_fg: [0xFF, 0xFF, 0xFF, 0xFF],
                strong_surface: [0xC4, 0xC8, 0xDA, 0xFF],
                close_hover: [0xF5, 0x2A, 0x65, 0xFF],
            },
            "dracula" => Self {
                bg: [0x28, 0x2A, 0x36, 0xFF],
                fg: [0xF8, 0xF8, 0xF2, 0xFF],
                input: [0x34, 0x37, 0x46, 0xFF],
                surface: [0x34, 0x37, 0x46, 0xFF],
                muted_surface: [0x21, 0x22, 0x2C, 0xFF],
                user_bubble: [0x44, 0x47, 0x5A, 0xFF],
                border: [0x62, 0x72, 0xA4, 0xFF],
                gold: [0xBD, 0x93, 0xF9, 0xFF],
                line: [0x44, 0x47, 0x5A, 0xFF],
                button_bg: [0xBD, 0x93, 0xF9, 0xFF],
                button_fg: [0x28, 0x2A, 0x36, 0xFF],
                strong_surface: [0x44, 0x47, 0x5A, 0xFF],
                close_hover: [0xFF, 0x55, 0x55, 0xFF],
            },
            "nord" => Self {
                bg: [0x2E, 0x34, 0x40, 0xFF],
                fg: [0xEC, 0xEF, 0xF4, 0xFF],
                input: [0x3B, 0x42, 0x52, 0xFF],
                surface: [0x3B, 0x42, 0x52, 0xFF],
                muted_surface: [0x27, 0x2C, 0x36, 0xFF],
                user_bubble: [0x43, 0x4C, 0x5E, 0xFF],
                border: [0x4C, 0x56, 0x6A, 0xFF],
                gold: [0x88, 0xC0, 0xD0, 0xFF],
                line: [0x4C, 0x56, 0x6A, 0xFF],
                button_bg: [0x88, 0xC0, 0xD0, 0xFF],
                button_fg: [0x2E, 0x34, 0x40, 0xFF],
                strong_surface: [0x43, 0x4C, 0x5E, 0xFF],
                close_hover: [0xBF, 0x61, 0x6A, 0xFF],
            },
            "gruvbox-dark" => Self {
                bg: [0x28, 0x28, 0x28, 0xFF],
                fg: [0xEB, 0xDB, 0xB2, 0xFF],
                input: [0x3C, 0x38, 0x36, 0xFF],
                surface: [0x3C, 0x38, 0x36, 0xFF],
                muted_surface: [0x1D, 0x20, 0x21, 0xFF],
                user_bubble: [0x50, 0x49, 0x45, 0xFF],
                border: [0x92, 0x83, 0x74, 0xFF],
                gold: [0xFA, 0xBD, 0x2F, 0xFF],
                line: [0x66, 0x5C, 0x54, 0xFF],
                button_bg: [0xD7, 0x99, 0x21, 0xFF],
                button_fg: [0x28, 0x28, 0x28, 0xFF],
                strong_surface: [0x50, 0x49, 0x45, 0xFF],
                close_hover: [0xCC, 0x24, 0x1D, 0xFF],
            },
            "gruvbox-light" => Self {
                bg: [0xFB, 0xF1, 0xC7, 0xFF],
                fg: [0x3C, 0x38, 0x36, 0xFF],
                input: [0xF9, 0xF5, 0xD7, 0xFF],
                surface: [0xEB, 0xDB, 0xB2, 0xFF],
                muted_surface: [0xF2, 0xE5, 0xBC, 0xFF],
                user_bubble: [0xD5, 0xC4, 0xA1, 0xFF],
                border: [0x92, 0x83, 0x74, 0xFF],
                gold: [0xB5, 0x76, 0x14, 0xFF],
                line: [0xBD, 0xAE, 0x93, 0xFF],
                button_bg: [0xB5, 0x76, 0x14, 0xFF],
                button_fg: [0xFB, 0xF1, 0xC7, 0xFF],
                strong_surface: [0xD5, 0xC4, 0xA1, 0xFF],
                close_hover: [0x9D, 0x00, 0x06, 0xFF],
            },
            "one-dark" => Self {
                bg: [0x28, 0x2C, 0x34, 0xFF],
                fg: [0xAB, 0xB2, 0xBF, 0xFF],
                input: [0x21, 0x25, 0x2B, 0xFF],
                surface: [0x31, 0x36, 0x40, 0xFF],
                muted_surface: [0x21, 0x25, 0x2B, 0xFF],
                user_bubble: [0x3E, 0x44, 0x51, 0xFF],
                border: [0x5C, 0x63, 0x70, 0xFF],
                gold: [0x61, 0xAF, 0xEF, 0xFF],
                line: [0x4B, 0x52, 0x63, 0xFF],
                button_bg: [0x61, 0xAF, 0xEF, 0xFF],
                button_fg: [0x28, 0x2C, 0x34, 0xFF],
                strong_surface: [0x3E, 0x44, 0x51, 0xFF],
                close_hover: [0xE0, 0x6C, 0x75, 0xFF],
            },
            "one-light" => Self::light(),
            "solarized-dark" => Self {
                bg: [0x00, 0x2B, 0x36, 0xFF],
                fg: [0x93, 0xA1, 0xA1, 0xFF],
                input: [0x07, 0x36, 0x42, 0xFF],
                surface: [0x07, 0x36, 0x42, 0xFF],
                muted_surface: [0x00, 0x21, 0x2B, 0xFF],
                user_bubble: [0x11, 0x48, 0x57, 0xFF],
                border: [0x58, 0x6E, 0x75, 0xFF],
                gold: [0x26, 0x8B, 0xD2, 0xFF],
                line: [0x58, 0x6E, 0x75, 0xFF],
                button_bg: [0x26, 0x8B, 0xD2, 0xFF],
                button_fg: [0xFD, 0xF6, 0xE3, 0xFF],
                strong_surface: [0x11, 0x48, 0x57, 0xFF],
                close_hover: [0xDC, 0x32, 0x2F, 0xFF],
            },
            "solarized-light" => Self::light(),
            "kanagawa" => Self {
                bg: [0x1F, 0x1F, 0x28, 0xFF],
                fg: [0xDC, 0xD7, 0xBA, 0xFF],
                input: [0x2A, 0x2A, 0x37, 0xFF],
                surface: [0x2A, 0x2A, 0x37, 0xFF],
                muted_surface: [0x16, 0x16, 0x1D, 0xFF],
                user_bubble: [0x36, 0x36, 0x46, 0xFF],
                border: [0x72, 0x71, 0x69, 0xFF],
                gold: [0x7E, 0x9C, 0xD8, 0xFF],
                line: [0x54, 0x54, 0x6D, 0xFF],
                button_bg: [0x7E, 0x9C, 0xD8, 0xFF],
                button_fg: [0x1F, 0x1F, 0x28, 0xFF],
                strong_surface: [0x36, 0x36, 0x46, 0xFF],
                close_hover: [0xE8, 0x24, 0x24, 0xFF],
            },
            "kanagawa-lotus" => Self::light(),
            "rose-pine" => Self {
                bg: [0x19, 0x17, 0x24, 0xFF],
                fg: [0xE0, 0xDE, 0xF4, 0xFF],
                input: [0x1F, 0x1D, 0x2E, 0xFF],
                surface: [0x26, 0x23, 0x3A, 0xFF],
                muted_surface: [0x1F, 0x1D, 0x2E, 0xFF],
                user_bubble: [0x40, 0x3D, 0x52, 0xFF],
                border: [0x6E, 0x6A, 0x86, 0xFF],
                gold: [0xC4, 0xA7, 0xE7, 0xFF],
                line: [0x52, 0x4F, 0x67, 0xFF],
                button_bg: [0xC4, 0xA7, 0xE7, 0xFF],
                button_fg: [0x19, 0x17, 0x24, 0xFF],
                strong_surface: [0x40, 0x3D, 0x52, 0xFF],
                close_hover: [0xEB, 0x6F, 0x92, 0xFF],
            },
            "rose-pine-dawn" => Self::light(),
            "vesper" => Self {
                bg: [0x10, 0x10, 0x10, 0xFF],
                fg: [0xFF, 0xFF, 0xFF, 0xFF],
                input: [0x1C, 0x1C, 0x1C, 0xFF],
                surface: [0x1C, 0x1C, 0x1C, 0xFF],
                muted_surface: [0x14, 0x14, 0x14, 0xFF],
                user_bubble: [0x34, 0x34, 0x34, 0xFF],
                border: [0x7E, 0x7E, 0x7E, 0xFF],
                gold: [0xFF, 0xC7, 0x99, 0xFF],
                line: [0x44, 0x44, 0x44, 0xFF],
                button_bg: [0xFF, 0xC7, 0x99, 0xFF],
                button_fg: [0x10, 0x10, 0x10, 0xFF],
                strong_surface: [0x34, 0x34, 0x34, 0xFF],
                close_hover: [0xFF, 0x80, 0x80, 0xFF],
            },
            "sodashitsu-light" => Self::light(),
            "sodashitsu-dark" => Self::dark(),
            _ => base,
        }
    }
}

const COLOR_THEMES: [(&str, &str); 19] = [
    ("default", "標準 (外観連動)"),
    ("sodashitsu-dark", "Sodashitsu Dark"),
    ("sodashitsu-light", "Sodashitsu Light"),
    ("catppuccin-mocha", "Catppuccin Mocha"),
    ("catppuccin-latte", "Catppuccin Latte"),
    ("tokyo-night", "Tokyo Night"),
    ("tokyo-night-day", "Tokyo Night Day"),
    ("dracula", "Dracula"),
    ("nord", "Nord"),
    ("gruvbox-dark", "Gruvbox Dark"),
    ("gruvbox-light", "Gruvbox Light"),
    ("one-dark", "One Dark"),
    ("one-light", "One Light"),
    ("solarized-dark", "Solarized Dark"),
    ("solarized-light", "Solarized Light"),
    ("kanagawa", "Kanagawa"),
    ("kanagawa-lotus", "Kanagawa Lotus"),
    ("rose-pine", "Rosé Pine"),
    ("vesper", "Vesper"),
];

fn os_prefers_light_theme() -> bool {
    let output = Command::new("reg")
        .env_remove("SODA_AIV_TOKEN")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "/v",
            "AppsUseLightTheme",
        ])
        .creation_flags(0x0800_0000)
        .output();
    if let Ok(out) = output {
        let s = String::from_utf8_lossy(&out.stdout);
        return s.contains("0x1");
    }
    false
}

fn colorref(c: [u8; 4]) -> COLORREF {
    (c[0] as u32) | ((c[1] as u32) << 8) | ((c[2] as u32) << 16)
}

#[derive(Clone, Copy, Debug)]
pub struct HitRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl HitRect {
    fn contains(self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

#[derive(Clone, Debug)]
struct ChatMessage {
    is_user: bool,
    text: String,
}

#[derive(Clone, Debug)]
pub struct NativePreferences {
    pub enabled: bool,
    pub mode: String,         // "character" | "tray"
    pub appearance: String,   // "dark" | "light" | "system" | "sodashitsu"
    pub color_theme: String,  // "default" or one of COLOR_THEMES
    pub window_layer: String, // "front" | "normal"
    pub character_id: String, // builtin or "custom:<id>"
    pub character_size: u32,  // 64..=512
    pub idle_floating: bool,
    pub icon_rotation: bool,
    pub reduced_motion: bool,
    pub follow_system_motion: bool,
    pub hide_on_fullscreen: bool,
    pub quiet_fullscreen: bool,
    pub mute: bool,
    pub remote_notifications: bool,
    pub portrait_pos: Option<(i32, i32)>,
    pub server_url: Option<String>,
    pub voice_enabled: bool,
    pub voice_engine: String, // "os" | "core" | "voicevox"
    pub voicevox_origin: String,
    pub voicevox_style_id: u32,
    pub voice_choices: VoiceChoices,
    pub voice_follow_character: bool,
    pub allow_plugin_characters: bool,
    pub allow_plugin_views: bool,
    pub allow_plugin_actions: bool,
    pub transcription_provider: String, // "agent" | "local"
    pub transcription_enabled: bool,
    pub transcription_origin: String,
    pub ocr_provider: String, // "agent" | "local"
    pub ocr_enabled: bool,
    pub ocr_executable: String,
    pub ocr_language: String,
}

impl NativePreferences {
    pub fn effective_reduced_motion(&self) -> bool {
        if self.reduced_motion {
            return true;
        }
        if self.follow_system_motion {
            let mut anim: i32 = 1;
            let ok = unsafe { SystemParametersInfoW(0x1042, 0, (&mut anim as *mut i32).cast(), 0) };
            if ok != 0 && anim == 0 {
                return true;
            }
        }
        false
    }
}

impl Default for NativePreferences {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: "character".to_owned(),
            appearance: "dark".to_owned(),
            color_theme: "default".to_owned(),
            window_layer: "front".to_owned(),
            character_id: "captain-female".to_owned(),
            character_size: 220,
            idle_floating: false,
            icon_rotation: true,
            reduced_motion: false,
            follow_system_motion: true,
            hide_on_fullscreen: false,
            quiet_fullscreen: true,
            mute: false,
            remote_notifications: false,
            portrait_pos: None,
            server_url: None,
            voice_enabled: false,
            voice_engine: "os".to_owned(),
            voicevox_origin: "http://127.0.0.1:50021".to_owned(),
            voicevox_style_id: 3,
            voice_choices: VoiceChoices::direct(),
            voice_follow_character: true,
            allow_plugin_characters: true,
            allow_plugin_views: true,
            allow_plugin_actions: true,
            transcription_provider: "agent".to_owned(),
            transcription_enabled: true,
            transcription_origin: "http://127.0.0.1:8080".to_owned(),
            ocr_provider: "local".to_owned(),
            ocr_enabled: true,
            ocr_executable: "tesseract".to_owned(),
            ocr_language: "jpn+eng".to_owned(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct LiveAgentItem {
    pub label: String,
    pub state: String, // "working" | "blocked" | "idle" | "done"
    pub workspace_id: String,
    pub tab_id: String,
    pub pane_id: String,
    pub kind: String,
}

#[derive(Clone, Debug)]
pub struct LiveNoticeItem {
    pub id: String,
    pub title: String,
    pub message: String,
    pub kind: String, // "attention" | "info" | "reminder"
    pub pane_id: String,
    pub summary: Option<String>,
}

#[derive(Clone, Debug)]
pub struct LiveReminderItem {
    pub id: String,
    pub title: String,
    pub message: String,
    pub due_at_ms: u64,
    pub fired: bool,
}

#[derive(Clone, Debug, Default)]
struct LiveSnapshot {
    connected: bool,
    agents: Vec<LiveAgentItem>,
    notices: Vec<LiveNoticeItem>,
    reminders: Vec<LiveReminderItem>,
    session_kind: Option<String>,
    session_pane_id: Option<String>,
    session_ready: bool,
}

pub fn any_agent_working() -> bool {
    LIVE_SNAPSHOT
        .lock()
        .ok()
        .and_then(|g| {
            g.as_ref()
                .map(|s| s.agents.iter().any(|a| a.state == "working"))
        })
        .unwrap_or(false)
}

#[derive(Default)]
struct AgentNoticeTracker {
    initialized: bool,
    completion_seq: std::collections::BTreeMap<String, u64>,
    prev_state: std::collections::BTreeMap<String, String>,
    blocked_round: std::collections::BTreeMap<String, u64>,
}

static LIVE_SNAPSHOT: Mutex<Option<LiveSnapshot>> = Mutex::new(None);
static LIVE_POLLING: AtomicBool = AtomicBool::new(false);
static SEEN_NOTICE_IDS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static AGENT_NOTICE_TRACKER: Mutex<AgentNoticeTracker> = Mutex::new(AgentNoticeTracker {
    initialized: false,
    completion_seq: std::collections::BTreeMap::new(),
    prev_state: std::collections::BTreeMap::new(),
    blocked_round: std::collections::BTreeMap::new(),
});
static RECORD_CTRL: Mutex<Option<crate::audio_recording::RecordControl>> = Mutex::new(None);
static LAST_RECORD_STATUS: Mutex<Option<String>> = Mutex::new(None);
static PENDING_CHAT_REPLIES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static LAST_CHAT_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static EMOTION_STATE: Mutex<Option<(std::time::Instant, u8)>> = Mutex::new(None);
static FULLSCREEN_SUPPRESS: AtomicBool = AtomicBool::new(false);
static SPEAKERS_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static PENDING_SPEAKERS: Mutex<Option<Result<Vec<ExternalSpeaker>, String>>> = Mutex::new(None);

fn invalidate_speaker_request() -> u64 {
    let mut pending = PENDING_SPEAKERS.lock().unwrap_or_else(|e| e.into_inner());
    pending.take();
    SPEAKERS_GEN.fetch_add(1, Ordering::AcqRel) + 1
}

static LOCAL_REMINDERS: Mutex<Vec<(std::time::Instant, String)>> = Mutex::new(Vec::new());

pub fn set_fullscreen_active(active: bool) {
    FULLSCREEN_SUPPRESS.store(active, Ordering::Release);
}

/// Returns current transient emotion: 0 = neutral, 1 = happy, 2 = alert.
pub fn current_emotion() -> u8 {
    if let Ok(mut guard) = EMOTION_STATE.lock() {
        if let Some((until, code)) = *guard {
            if std::time::Instant::now() < until {
                return code;
            }
            *guard = None;
        }
    }
    0
}

fn trigger_emotion(code: u8, secs: u64) {
    if let Ok(mut guard) = EMOTION_STATE.lock() {
        *guard = Some((
            std::time::Instant::now() + std::time::Duration::from_secs(secs),
            code,
        ));
    }
}

fn read_clipboard_text() -> Option<String> {
    let out = Command::new("powershell.exe")
        .env_remove("SODA_AIV_TOKEN")
        .creation_flags(0x0800_0000)
        .args([
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-Command",
            "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; Get-Clipboard -Raw",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).into_owned();
    let trimmed = s.trim_end_matches(&['\r', '\n'][..]);
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn append_clipboard_history(entry: &str) {
    let trimmed = entry.trim();
    if trimmed.is_empty() {
        return;
    }
    let path = app_data_dir().join("clipboard-history.json");
    let mut items: Vec<String> = fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    items.retain(|x| x != trimmed);
    items.insert(0, trimmed.chars().take(1024).collect());
    items.truncate(20);
    if let Ok(bytes) = serde_json::to_vec(&items) {
        let _ = fs::write(&path, bytes);
    }
}

pub fn check_due_local_reminders() {
    let now = std::time::Instant::now();
    let due: Vec<String> = if let Ok(mut list) = LOCAL_REMINDERS.lock() {
        let mut fired = Vec::new();
        list.retain(|(at, msg)| {
            if *at <= now {
                fired.push(msg.clone());
                false
            } else {
                true
            }
        });
        fired
    } else {
        Vec::new()
    };
    let prefs = UI.with(|cell| cell.borrow().as_ref().map(|ui| ui.prefs.clone()));
    for msg in due {
        show_notice_popup("リマインダー", &msg);
        if let Some(p) = prefs.clone()
            && p.voice_enabled
        {
            speak_text_async(format!("リマインダーです。{msg}"), p);
        }
    }
}

fn capture_primary_screen_png() -> Result<PathBuf, String> {
    let w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    if w <= 0 || h <= 0 {
        return Err("画面サイズを取得できませんでした。".into());
    }
    let screen_dc = unsafe { GetDC(null_mut()) };
    let mem_dc = unsafe { CreateCompatibleDC(screen_dc) };
    let hbm = unsafe { CreateCompatibleBitmap(screen_dc, w, h) };
    if screen_dc.is_null() || mem_dc.is_null() || hbm.is_null() {
        unsafe {
            if !hbm.is_null() {
                DeleteObject(hbm);
            }
            if !mem_dc.is_null() {
                DeleteDC(mem_dc);
            }
            if !screen_dc.is_null() {
                ReleaseDC(null_mut(), screen_dc);
            }
        }
        return Err("画面キャプチャの初期化に失敗しました。".into());
    }
    let old = unsafe { SelectObject(mem_dc, hbm) };
    let ok = unsafe { BitBlt(mem_dc, 0, 0, w, h, screen_dc, 0, 0, SRCCOPY) };
    let mut bmi: BITMAPINFO = unsafe { zeroed() };
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -h;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;
    let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
    let lines = if ok != 0 {
        unsafe {
            GetDIBits(
                mem_dc,
                hbm,
                0,
                h as u32,
                bgra.as_mut_ptr().cast(),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        }
    } else {
        0
    };
    unsafe {
        SelectObject(mem_dc, old);
        DeleteObject(hbm);
        DeleteDC(mem_dc);
        ReleaseDC(null_mut(), screen_dc);
    }
    if lines == 0 {
        return Err("画面ビットマップの取得に失敗しました。".into());
    }
    let mut rgba = vec![0u8; bgra.len()];
    for (src, dst) in bgra.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = 255;
    }
    let dir = app_data_dir().join("captures");
    fs::create_dir_all(&dir).map_err(|e| format!("保存先フォルダ作成失敗: {e}"))?;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let out_path = dir.join(format!("capture-{ts}.png"));
    let file = fs::File::create(&out_path).map_err(|e| format!("PNGファイル作成失敗: {e}"))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc
        .write_header()
        .map_err(|e| format!("PNGヘッダ書込失敗: {e}"))?;
    writer
        .write_image_data(&rgba)
        .map_err(|e| format!("PNGデータ書込失敗: {e}"))?;
    Ok(out_path)
}

fn toggle_audio_recording() -> String {
    if let Ok(mut guard) = RECORD_CTRL.lock()
        && let Some(ctrl) = guard.take()
    {
        ctrl.request_stop();
        return "録音を停止しました。WAVを保存しています...".to_owned();
    }
    let ctrl = crate::audio_recording::RecordControl::new();
    let ctrl_bg = ctrl.clone();
    let portrait_raw = UI.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|ui| ui.portrait_hwnd as usize)
            .unwrap_or(0)
    });
    if let Ok(mut guard) = RECORD_CTRL.lock() {
        *guard = Some(ctrl);
    }
    std::thread::spawn(move || {
        let msg = match crate::audio_recording::record_pcm(
            None,
            std::time::Duration::from_secs(60),
            &ctrl_bg,
        ) {
            Ok(
                crate::audio_recording::RecordOutcome::Completed(buf)
                | crate::audio_recording::RecordOutcome::Stopped(buf),
            ) => match crate::audio_recording::encode_wav_pcm16_mono(&buf.pcm_bytes) {
                Ok(wav) => {
                    let dir = app_data_dir().join("recordings");
                    let _ = fs::create_dir_all(&dir);
                    let ts = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let path = dir.join(format!("rec-{ts}.wav"));
                    match fs::write(&path, wav) {
                        Ok(()) => format!("録音を保存しました: {}", path.display()),
                        Err(e) => format!("録音保存失敗: {e}"),
                    }
                }
                Err(e) => format!("WAV変換失敗: {}", e.message()),
            },
            Ok(crate::audio_recording::RecordOutcome::Cancelled) => {
                "録音をキャンセルしました".to_owned()
            }
            Err(e) => format!("録音失敗: {}", e.message()),
        };
        if let Ok(mut guard) = RECORD_CTRL.lock() {
            *guard = None;
        }
        if let Ok(mut st) = LAST_RECORD_STATUS.lock() {
            *st = Some(msg);
        }
        if portrait_raw != 0 {
            unsafe {
                PostMessageW(portrait_raw as HWND, WM_LIVE_SYNC, 0, 0);
            }
        }
    });
    "録音中です（最大60秒）。もう一度押すと停止・保存します。".to_owned()
}

fn decode_http_response_body(headers: &str, body: &[u8]) -> Vec<u8> {
    let is_chunked = headers.lines().any(|l| {
        l.to_ascii_lowercase().starts_with("transfer-encoding:")
            && l.to_ascii_lowercase().contains("chunked")
    });
    if !is_chunked {
        return body.to_vec();
    }
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < body.len() {
        let Some(rel_end) = body[pos..].windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_line = std::str::from_utf8(&body[pos..pos + rel_end]).unwrap_or("");
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let Ok(chunk_len) = usize::from_str_radix(size_hex, 16) else {
            break;
        };
        pos += rel_end + 2;
        if chunk_len == 0 || pos + chunk_len > body.len() {
            break;
        }
        out.extend_from_slice(&body[pos..pos + chunk_len]);
        pos += chunk_len + 2;
    }
    out
}

fn http_get_loopback_json(server_url: &str, session: &str, path: &str) -> Option<Value> {
    use std::io::{Read, Write};
    use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
    use std::time::Duration;
    let rest = server_url
        .trim()
        .trim_end_matches('/')
        .strip_prefix("http://")?;
    let (host, port_str) = rest.split_once(':')?;
    if !matches!(host, "127.0.0.1" | "localhost") {
        return None;
    }
    let port: u16 = port_str.parse().ok()?;
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let device_id = device_identity_fingerprint();
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nCookie: soda_rust_session={session}\r\nX-Soda-Device-Id: {device_id}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).ok()?;
    let mut raw = Vec::new();
    stream.take(2 * 1024 * 1024).read_to_end(&mut raw).ok()?;
    let header_end = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let header_str = std::str::from_utf8(&raw[..header_end]).ok()?;
    let status_line = header_str.lines().next()?;
    let code: u16 = status_line.split_whitespace().nth(1)?.parse().ok()?;
    if code != 200 {
        return None;
    }
    let decoded = decode_http_response_body(header_str, &raw[header_end + 4..]);
    serde_json::from_slice(&decoded).ok()
}

fn http_post_loopback_json(
    server_url: &str,
    session: &str,
    path: &str,
    body: &Value,
) -> Option<Value> {
    use std::io::{Read, Write};
    use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
    use std::time::Duration;
    let rest = server_url
        .trim()
        .trim_end_matches('/')
        .strip_prefix("http://")?;
    let (host, port_str) = rest.split_once(':')?;
    if !matches!(host, "127.0.0.1" | "localhost") {
        return None;
    }
    let port: u16 = port_str.parse().ok()?;
    let payload = serde_json::to_vec(body).ok()?;
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let device_id = device_identity_fingerprint();
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nCookie: soda_rust_session={session}\r\nX-Soda-Device-Id: {device_id}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload.len()
    );
    stream.write_all(req.as_bytes()).ok()?;
    stream.write_all(&payload).ok()?;
    let mut raw = Vec::new();
    stream.take(512 * 1024).read_to_end(&mut raw).ok()?;
    let header_end = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let header_str = std::str::from_utf8(&raw[..header_end]).ok()?;
    let status_line = header_str.lines().next()?;
    let code: u16 = status_line.split_whitespace().nth(1)?.parse().ok()?;
    if code != 200 {
        return None;
    }
    let decoded = decode_http_response_body(header_str, &raw[header_end + 4..]);
    serde_json::from_slice(&decoded).ok()
}

fn device_identity_fingerprint() -> String {
    let path = app_data_dir().join("device-id.txt");
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let trimmed = existing.trim();
        if trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
            return trimmed.to_owned();
        }
    }
    let id = {
        use std::collections::hash_map::RandomState;
        use std::hash::{BuildHasher, Hasher};
        let mut hex = String::with_capacity(64);
        for i in 0..4u64 {
            let mut h = RandomState::new().build_hasher();
            h.write_u64(i);
            h.write_u32(std::process::id());
            hex.push_str(&format!("{:016x}", h.finish()));
        }
        hex
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, &id);
    id
}

pub fn start_sse_listener() {
    static SSE_STARTED: AtomicBool = AtomicBool::new(false);
    let (portrait_raw, server_url) = UI.with(|cell| {
        let guard = cell.borrow();
        match guard.as_ref() {
            Some(ui) => (ui.portrait_hwnd as usize, ui.prefs.server_url.clone()),
            None => (0, None),
        }
    });
    let Some(url) = server_url else {
        return;
    };
    let Ok(session) = std::env::var("SODA_SESSION") else {
        return;
    };
    if SSE_STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let device_id = device_identity_fingerprint();
    std::thread::spawn(move || {
        use std::io::{BufRead, Write};
        use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
        use std::time::Duration;
        let port = url
            .strip_prefix("http://127.0.0.1:")
            .or_else(|| url.strip_prefix("http://localhost:"))
            .and_then(|s| s.split('/').next())
            .and_then(|p| p.parse::<u16>().ok());
        let _ = http_post_loopback_json(
            &url,
            &session,
            "/api/v1/assistant/ensure",
            &serde_json::json!({}),
        );
        loop {
            if let Some(port) = port {
                let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
                if let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_secs(2)) {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
                    let req = format!(
                        "GET /api/v1/assistant/events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nCookie: soda_rust_session={session}\r\nX-Soda-Device-Id: {device_id}\r\nAccept: text/event-stream\r\nConnection: keep-alive\r\n\r\n"
                    );
                    if stream.write_all(req.as_bytes()).is_ok() {
                        let mut reader = std::io::BufReader::new(stream);
                        let mut status_line = String::new();
                        if reader.read_line(&mut status_line).is_ok()
                            && status_line.contains(" 200 ")
                        {
                            for line in reader.lines() {
                                match line {
                                    Ok(l) if l.starts_with("data:") => {
                                        if !LIVE_POLLING.swap(true, Ordering::AcqRel) {
                                            spawn_live_sync_worker(
                                                portrait_raw,
                                                url.clone(),
                                                session.clone(),
                                            );
                                        }
                                    }
                                    Ok(_) => {}
                                    Err(_) => break,
                                }
                            }
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

pub fn trigger_live_sync_async() {
    if LIVE_POLLING.swap(true, Ordering::AcqRel) {
        return;
    }
    let (portrait_raw, server_url) = UI.with(|cell| {
        let guard = cell.borrow();
        match guard.as_ref() {
            Some(ui) => (ui.portrait_hwnd as usize, ui.prefs.server_url.clone()),
            None => (0, None),
        }
    });
    let Some(url) = server_url else {
        LIVE_POLLING.store(false, Ordering::Release);
        return;
    };
    let Ok(session) = std::env::var("SODA_SESSION") else {
        LIVE_POLLING.store(false, Ordering::Release);
        return;
    };
    spawn_live_sync_worker(portrait_raw, url, session);
}

fn spawn_live_sync_worker(portrait_raw: usize, url: String, session: String) {
    std::thread::spawn(move || {
        let mut snap = LiveSnapshot::default();
        if let Some(state) = http_get_loopback_json(&url, &session, "/api/v1/state") {
            snap.connected = true;
            let workspaces = state
                .get("snapshot")
                .and_then(|s| s.get("workspaces"))
                .or_else(|| state.get("workspaces"))
                .and_then(Value::as_array);
            if let Some(workspaces) = workspaces {
                for ws in workspaces {
                    let ws_name = ws.get("label").and_then(Value::as_str).unwrap_or("ws");
                    if let Some(tabs) = ws.get("tabs").and_then(Value::as_array) {
                        for tab in tabs {
                            let tab_name =
                                tab.get("label").and_then(Value::as_str).unwrap_or("tab");
                            if let Some(panes) = tab.get("panes").and_then(Value::as_array) {
                                let ws_id = ws
                                    .get("id")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned();
                                let tab_id = tab
                                    .get("id")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned();
                                for pane in panes {
                                    let p_id = pane
                                        .get("id")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_owned();
                                    let p_name = pane
                                        .get("label")
                                        .and_then(Value::as_str)
                                        .filter(|s| !s.is_empty())
                                        .unwrap_or("terminal");
                                    let agent_obj = pane.get("agent");
                                    let kind = agent_obj
                                        .and_then(|a| a.get("kind"))
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_owned();
                                    let state = agent_obj
                                        .and_then(|a| a.get("state"))
                                        .and_then(Value::as_str)
                                        .unwrap_or("idle")
                                        .to_owned();
                                    snap.agents.push(LiveAgentItem {
                                        label: format!("[{ws_name}] {tab_name} / {p_name}"),
                                        state,
                                        workspace_id: ws_id.clone(),
                                        tab_id: tab_id.clone(),
                                        pane_id: p_id,
                                        kind,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(vm) = http_get_loopback_json(&url, &session, "/api/v1/view-model") {
            snap.connected = true;
            if let Some(arr) = vm.get("agents").and_then(Value::as_array) {
                let mut tracker = AGENT_NOTICE_TRACKER.lock().ok();
                let is_baseline = tracker.as_ref().is_some_and(|t| !t.initialized);
                for ag in arr {
                    let pane_id = ag
                        .get("paneId")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    if pane_id.is_empty() {
                        continue;
                    }
                    let ws_id = ag
                        .get("workspaceId")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let tab_id = ag
                        .get("tabId")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let pane_label = ag
                        .get("paneLabel")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("terminal")
                        .to_owned();
                    let kind = ag
                        .get("kind")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let kind_label = ag
                        .get("kindLabel")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(if kind.is_empty() {
                            "エージェント"
                        } else {
                            kind.as_str()
                        })
                        .to_owned();
                    let state = ag
                        .get("state")
                        .and_then(Value::as_str)
                        .unwrap_or("idle")
                        .to_owned();
                    let completion_seq =
                        ag.get("completionSeq").and_then(Value::as_u64).unwrap_or(0);
                    let seen_seq = ag.get("seenSeq").and_then(Value::as_u64).unwrap_or(0);

                    if let Some(existing) = snap.agents.iter_mut().find(|a| a.pane_id == pane_id) {
                        existing.state = state.clone();
                        if !kind.is_empty() {
                            existing.kind = kind.clone();
                        }
                        if !pane_label.is_empty() {
                            existing.label = pane_label.clone();
                        }
                    } else {
                        snap.agents.push(LiveAgentItem {
                            label: pane_label.clone(),
                            state: state.clone(),
                            workspace_id: ws_id,
                            tab_id,
                            pane_id: pane_id.clone(),
                            kind: kind.clone(),
                        });
                    }

                    if let Some(t) = tracker.as_mut() {
                        let prev_seq = t.completion_seq.get(&pane_id).copied().unwrap_or(0);
                        let prev_st = t.prev_state.get(&pane_id).cloned().unwrap_or_default();
                        if state == "blocked" && prev_st != "blocked" {
                            let round = t.blocked_round.entry(pane_id.clone()).or_insert(0);
                            *round += 1;
                        }
                        let round = t.blocked_round.get(&pane_id).copied().unwrap_or(0);
                        t.completion_seq.insert(pane_id.clone(), completion_seq);
                        t.prev_state.insert(pane_id.clone(), state.clone());

                        if is_baseline {
                            if let Ok(mut seen) = SEEN_NOTICE_IDS.lock() {
                                if completion_seq > 0 {
                                    let done_id = format!("agent-done:{pane_id}:{completion_seq}");
                                    if !seen.contains(&done_id) {
                                        seen.push(done_id);
                                    }
                                }
                                if state == "blocked" && round > 0 {
                                    let blk_id = format!("agent-blocked:{pane_id}:{round}");
                                    if !seen.contains(&blk_id) {
                                        seen.push(blk_id);
                                    }
                                }
                            }
                        } else {
                            if state == "blocked" && round > 0 {
                                snap.notices.push(LiveNoticeItem {
                                    id: format!("agent-blocked:{pane_id}:{round}"),
                                    title: format!("入力待ち: {pane_label}"),
                                    message: format!("{kind_label} が確認・入力を待っています"),
                                    kind: "blocked".to_owned(),
                                    pane_id: pane_id.clone(),
                                    summary: None,
                                });
                            }
                            if (completion_seq > prev_seq && completion_seq > 0)
                                || (state == "done" && completion_seq > seen_seq)
                            {
                                snap.notices.push(LiveNoticeItem {
                                    id: format!("agent-done:{pane_id}:{completion_seq}"),
                                    title: format!("完了: {pane_label}"),
                                    message: format!("{kind_label} の操作が完了しました"),
                                    kind: "done".to_owned(),
                                    pane_id: pane_id.clone(),
                                    summary: None,
                                });
                            }
                        }
                    }
                }
                if let Some(t) = tracker.as_mut() {
                    t.initialized = true;
                }
            }
        }
        if let Some(ext) = http_get_loopback_json(&url, &session, "/api/v1/extension-notices") {
            snap.connected = true;
            if let Some(arr) = ext.get("notices").and_then(Value::as_array) {
                for n in arr {
                    let id = n
                        .get("notice_id")
                        .or_else(|| n.get("id"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let title = n
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or("通知")
                        .to_owned();
                    let message = n
                        .get("body")
                        .or_else(|| n.get("message"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let kind = n
                        .get("kind")
                        .and_then(Value::as_str)
                        .unwrap_or("attention")
                        .to_owned();
                    let pane_id = n
                        .get("pane_id")
                        .or_else(|| n.get("paneId"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let summary = n
                        .get("summary")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned);
                    if !id.is_empty() {
                        snap.notices.push(LiveNoticeItem {
                            id,
                            title,
                            message,
                            kind,
                            pane_id,
                            summary,
                        });
                    }
                }
            }
        }
        if let Some(rem) = http_get_loopback_json(&url, &session, "/api/v1/assistant/reminders") {
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            if let Some(arr) = rem.get("reminders").and_then(Value::as_array) {
                for r in arr {
                    let acked = r
                        .get("acknowledged")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let due = r.get("dueAtMs").and_then(Value::as_u64).unwrap_or(u64::MAX);
                    if !acked {
                        let id = r.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
                        let title = r
                            .get("title")
                            .and_then(Value::as_str)
                            .unwrap_or("リマインダー")
                            .to_owned();
                        let message = r
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                        if !id.is_empty() {
                            let fired = due <= now_ms;
                            snap.reminders.push(LiveReminderItem {
                                id: id.clone(),
                                title: title.clone(),
                                message: message.clone(),
                                due_at_ms: due,
                                fired,
                            });
                            if fired {
                                snap.notices.push(LiveNoticeItem {
                                    id: format!("rem:{id}"),
                                    title,
                                    message,
                                    kind: "reminder".to_owned(),
                                    pane_id: String::new(),
                                    summary: None,
                                });
                            }
                        }
                    }
                }
            }
        }
        if let Some(chat) = http_get_loopback_json(&url, &session, "/api/v1/assistant/chat") {
            if let Some(msgs) = chat.get("messages").and_then(Value::as_array) {
                let mut max_at = LAST_CHAT_AT.load(Ordering::Acquire);
                for m in msgs {
                    let role = m.get("role").and_then(Value::as_str).unwrap_or("");
                    let at = m.get("at").and_then(Value::as_u64).unwrap_or(0);
                    let text = m.get("text").and_then(Value::as_str).unwrap_or("");
                    if role == "assistant" && at > max_at && !text.is_empty() {
                        max_at = at;
                        if let Ok(mut pending) = PENDING_CHAT_REPLIES.lock() {
                            pending.push(text.to_owned());
                        }
                    }
                }
                LAST_CHAT_AT.store(max_at, Ordering::Release);
            }
        }
        if let Ok(mut guard) = LIVE_SNAPSHOT.lock() {
            *guard = Some(snap);
        }
        LIVE_POLLING.store(false, Ordering::Release);
        if portrait_raw != 0 {
            unsafe {
                PostMessageW(portrait_raw as HWND, WM_LIVE_SYNC, 0, 0);
            }
        }
    });
}

pub fn save_portrait_position(x: i32, y: i32) {
    UI.with(|cell| {
        if let Some(ui) = cell.borrow_mut().as_mut() {
            ui.prefs.portrait_pos = Some((x, y));
            let _ = save_native_preferences(&ui.prefs);
        }
    });
}

fn handle_speakers_ready() {
    let reply = PENDING_SPEAKERS.lock().ok().and_then(|mut sp| sp.take());
    if let Some(res) = reply {
        UI.with(|cell| {
            if let Some(s) = cell
                .borrow_mut()
                .as_mut()
                .and_then(|ui| ui.settings.as_mut())
            {
                match res {
                    Ok(list) if !list.is_empty() => {
                        let source = s
                            .draft
                            .voice_choices
                            .preferred(&s.draft.voicevox_origin)
                            .filter(|source| list.iter().any(|entry| entry.source == *source))
                            .unwrap_or(list[0].source);
                        s.voicevox_speakers = list;
                        s.select_engine(source);
                        s.status_text = format!(
                            "{}件取得。{} を選択中です。",
                            s.voicevox_speakers.len(),
                            source.label()
                        );
                    }
                    Ok(_) => {
                        s.status_text = "外部音声の話者が見つかりませんでした。".to_owned();
                    }
                    Err(msg) => {
                        s.status_text = msg;
                    }
                }
            }
        });
        redraw_settings();
    }
}

pub fn handle_live_sync_message() {
    if let Ok(mut rec_st) = LAST_RECORD_STATUS.lock()
        && let Some(status) = rec_st.take()
    {
        UI.with(|cell| {
            if let Some(t) = cell.borrow_mut().as_mut().and_then(|ui| ui.tools.as_mut()) {
                t.status_text = status;
            }
        });
        redraw_tools();
    }
    let snap = LIVE_SNAPSHOT.lock().ok().and_then(|g| g.clone());
    if let Some(snap) = snap {
        let mut unseen: Option<LiveNoticeItem> = None;
        if let Ok(mut seen) = SEEN_NOTICE_IDS.lock() {
            for n in &snap.notices {
                if !seen.contains(&n.id) {
                    seen.push(n.id.clone());
                    unseen = Some(n.clone());
                }
            }
            if seen.len() > 256 {
                let drain = seen.len() - 256;
                seen.drain(..drain);
            }
        }
        let prefs = UI.with(|cell| cell.borrow().as_ref().map(|ui| ui.prefs.clone()));
        if let Some(notice) = unseen {
            trigger_emotion(2, 4);
            let fs = FULLSCREEN_SUPPRESS.load(Ordering::Acquire);
            let suppress_popup = prefs.as_ref().is_some_and(|p| p.hide_on_fullscreen) && fs;
            let suppress_voice = prefs
                .as_ref()
                .is_some_and(|p| p.mute || (p.quiet_fullscreen && fs));
            if !suppress_popup {
                show_notice_popup(&notice.title, &notice.message);
                if let Some(p) = prefs
                    && p.voice_enabled
                    && !suppress_voice
                {
                    speak_text_async(format!("{}。{}", notice.title, notice.message), p);
                }
            }
        }
    }
    let new_replies: Vec<String> = PENDING_CHAT_REPLIES
        .lock()
        .ok()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default();
    if !new_replies.is_empty() {
        trigger_emotion(1, 3);
        if let Some(last) = new_replies.last() {
            append_clipboard_history(last);
        }
        UI.with(|cell| {
            if let Some(ui) = cell.borrow_mut().as_mut()
                && let Some(b) = ui.bubble.as_mut()
            {
                for text in new_replies {
                    if b.messages
                        .last()
                        .is_none_or(|m| m.is_user || m.text != text)
                    {
                        b.messages.push(ChatMessage {
                            is_user: false,
                            text,
                        });
                    }
                }
                b.status_text = "応答を受信しました。".to_owned();
                b.scroll_y = b.max_scroll.saturating_add(160);
            }
        });
    }
    redraw_bubble();
    redraw_tools();
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomCharacter {
    pub id: String,
    pub name: String,
    pub file_name: String,
}

static VOICE_STOP: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

pub fn is_voice_speaking() -> bool {
    VOICE_STOP.lock().is_ok_and(|active| active.is_some())
}

pub fn stop_voice_playback() {
    if let Ok(mut guard) = VOICE_STOP.lock()
        && let Some(flag) = guard.take()
    {
        flag.store(true, Ordering::Release);
    }
}

pub fn speak_text_async(text: String, prefs: NativePreferences) {
    speak_with_feedback(text, prefs, None);
}

fn speak_with_feedback(text: String, prefs: NativePreferences, test: Option<(usize, usize)>) {
    if !prefs.voice_enabled || text.trim().is_empty() {
        return;
    }
    let clean_text = strip_markdown_for_tts(&text);
    if clean_text.is_empty() {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    {
        let Ok(mut active) = VOICE_STOP.lock() else {
            return;
        };
        if let Some(previous) = active.replace(stop.clone()) {
            previous.store(true, Ordering::Release);
        }
    }
    std::thread::spawn(move || {
        let success = if prefs.voice_engine == "voicevox" {
            prefs.voice_choices.active.is_some()
                && crate::windows_voice::play_external_http(
                    &prefs.voicevox_origin,
                    prefs.voice_choices.active,
                    prefs.voicevox_style_id,
                    &clean_text,
                    &stop,
                )
                .is_ok()
        } else if !stop.load(Ordering::Acquire) {
            let req = crate::os_speech::SpeechRequest {
                text: clean_text,
                voice: None,
                rate: crate::os_speech::DEFAULT_RATE,
                volume: crate::os_speech::DEFAULT_VOLUME,
                out_wav: None,
                timeout_ms: crate::os_speech::DEFAULT_TIMEOUT_MS,
            };
            crate::os_speech::speak(&req, &stop).is_ok()
        } else {
            false
        };
        // A superseded worker must never clear the next utterance.
        if let Ok(mut active) = VOICE_STOP.lock()
            && active.as_ref().is_some_and(|flag| Arc::ptr_eq(flag, &stop))
        {
            active.take();
        }
        if let Some((window, id)) = test {
            let status = if stop.load(Ordering::Acquire) {
                2
            } else {
                success as isize
            };
            unsafe {
                PostMessageW(window as HWND, WM_TEST_VOICE_DONE, id, status);
            }
        }
    });
}

fn strip_markdown_for_tts(raw: &str) -> String {
    let mut out = String::new();
    let mut in_code = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code || trimmed.is_empty() {
            continue;
        }
        let cleaned = trimmed
            .trim_start_matches(['#', '>', '-', '*', ' '])
            .replace(['`', '*', '_'], "");
        if !cleaned.is_empty() {
            if !out.is_empty() {
                out.push('。');
            }
            out.push_str(&cleaned);
        }
    }
    out.chars().take(400).collect()
}

fn app_data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Sodashitsu")
}

fn custom_characters_dir() -> PathBuf {
    app_data_dir().join("custom-characters")
}

fn custom_characters_index_path() -> PathBuf {
    app_data_dir().join("custom-characters.json")
}

pub fn list_custom_characters() -> Vec<CustomCharacter> {
    fs::read(custom_characters_index_path())
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<CustomCharacter>>(&b).ok())
        .unwrap_or_default()
}

fn save_custom_characters(list: &[CustomCharacter]) -> Result<(), String> {
    let dir = app_data_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("ディレクトリ作成失敗: {e}"))?;
    let bytes = serde_json::to_vec_pretty(list).map_err(|e| e.to_string())?;
    fs::write(custom_characters_index_path(), bytes).map_err(|e| format!("一覧保存失敗: {e}"))
}

pub fn custom_character_png_path(character_id: &str) -> Option<PathBuf> {
    let raw_id = character_id.strip_prefix("custom:")?;
    let list = list_custom_characters();
    let entry = list.into_iter().find(|c| c.id == raw_id)?;
    Some(custom_characters_dir().join(entry.file_name))
}

pub fn custom_character_png_bytes(character_id: &str) -> Option<Vec<u8>> {
    fs::read(custom_character_png_path(character_id)?).ok()
}

pub fn custom_character_name(character_id: &str) -> Option<String> {
    let raw_id = character_id.strip_prefix("custom:")?;
    list_custom_characters()
        .into_iter()
        .find(|c| c.id == raw_id)
        .map(|c| c.name)
}

fn sanitize_slug(input: &str) -> String {
    let mut s = String::new();
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            s.push(ch.to_ascii_lowercase());
        } else if !s.ends_with('_') && !s.is_empty() {
            s.push('_');
        }
    }
    let trimmed = s.trim_matches('_').to_owned();
    if trimmed.is_empty() {
        format!("char_{}", std::process::id())
    } else {
        trimmed.chars().take(48).collect()
    }
}

fn validate_png_bytes(bytes: &[u8]) -> Result<(), String> {
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || !bytes.starts_with(PNG_SIG) {
        return Err("PNG形式の画像ファイルを選んでください。".into());
    }
    if bytes.len() > 8 * 1024 * 1024 {
        return Err("PNGファイルが大きすぎます（8MiB以内）。".into());
    }
    Ok(())
}

fn add_custom_character_from_png(
    id_hint: &str,
    name: &str,
    png_bytes: &[u8],
) -> Result<CustomCharacter, String> {
    validate_png_bytes(png_bytes)?;
    let dir = custom_characters_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("保存先フォルダ作成失敗: {e}"))?;
    let mut list = list_custom_characters();
    let slug = sanitize_slug(id_hint);
    let file_name = format!("{slug}.png");
    fs::write(dir.join(&file_name), png_bytes).map_err(|e| format!("PNG保存失敗: {e}"))?;
    let entry = CustomCharacter {
        id: slug.clone(),
        name: name.chars().take(40).collect(),
        file_name,
    };
    list.retain(|c| c.id != slug);
    list.push(entry.clone());
    save_custom_characters(&list)?;
    Ok(entry)
}

fn remove_custom_character(character_id: &str) -> Result<bool, String> {
    let Some(raw_id) = character_id.strip_prefix("custom:") else {
        return Ok(false);
    };
    let mut list = list_custom_characters();
    let before = list.len();
    if let Some(found) = list.iter().find(|c| c.id == raw_id).cloned() {
        let _ = fs::remove_file(custom_characters_dir().join(&found.file_name));
    }
    list.retain(|c| c.id != raw_id);
    if list.len() != before {
        save_custom_characters(&list)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

fn pick_png_file(owner: HWND) -> Option<PathBuf> {
    let mut file_buf = vec![0u16; 1024];
    let filter: Vec<u16> = "PNG 画像 (*.png)\0*.png\0すべてのファイル (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title = wide("立ち絵PNGファイルを選択");
    let mut ofn: OPENFILENAMEW = unsafe { zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = file_buf.len() as u32;
    ofn.lpstrTitle = title.as_ptr();
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST;
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let end = file_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(file_buf.len());
    Some(PathBuf::from(std::ffi::OsString::from_wide(
        &file_buf[..end],
    )))
}

fn pick_folder(owner: HWND) -> Option<PathBuf> {
    let title = wide("キャラクター素材フォルダを選択 (casts.json + chars/ または PNGフォルダ)");
    let mut bi: BROWSEINFOW = unsafe { zeroed() };
    bi.hwndOwner = owner;
    bi.lpszTitle = title.as_ptr();
    bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
    let pidl = unsafe { SHBrowseForFolderW(&mut bi) };
    if pidl.is_null() {
        return None;
    }
    let mut path_buf = vec![0u16; 1024];
    let ok = unsafe { SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr()) };
    unsafe { CoTaskMemFree(pidl.cast()) };
    if ok == 0 {
        return None;
    }
    let end = path_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(path_buf.len());
    Some(PathBuf::from(std::ffi::OsString::from_wide(
        &path_buf[..end],
    )))
}

fn import_folder_characters(selected: &Path) -> Result<Vec<CustomCharacter>, String> {
    let mut imported = Vec::new();
    // 1. Try TypeScript yukkuri-work layout: casts.json + chars/<id>/normal.png
    let candidates = [
        selected.to_path_buf(),
        selected
            .join("skills")
            .join("video")
            .join("yukkuri-kaisetsu"),
    ];
    for root in candidates {
        let chars_dir = root.join("chars");
        let casts_path = root.join("casts.json");
        if chars_dir.is_dir() && casts_path.is_file() {
            let casts: Value = fs::read(&casts_path)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or(Value::Null);
            let entries =
                fs::read_dir(&chars_dir).map_err(|e| format!("charsフォルダ読込失敗: {e}"))?;
            for entry in entries.flatten().take(64) {
                let p = entry.path();
                if !p.is_dir() {
                    continue;
                }
                let normal = p.join("normal.png");
                if !normal.is_file() {
                    continue;
                }
                let id = entry.file_name().to_string_lossy().to_string();
                let label = casts
                    .get(&id)
                    .or_else(|| id.split('_').next().and_then(|k| casts.get(k)))
                    .and_then(|v| v.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or(&id);
                if let Ok(bytes) = fs::read(&normal)
                    && let Ok(added) = add_custom_character_from_png(&id, label, &bytes)
                {
                    let sub_dir = custom_characters_dir().join(&added.id);
                    let _ = fs::create_dir_all(&sub_dir);
                    for variant in [
                        "talk.png",
                        "open.png",
                        "mouth_open.png",
                        "happy.png",
                        "smile.png",
                        "blink.png",
                        "close.png",
                        "eye_close.png",
                        "eye_blink.png",
                        "eyes_closed.png",
                        "brow.png",
                        "eye.png",
                        "mouth.png",
                    ] {
                        let src = p.join(variant);
                        if src.is_file() {
                            let _ = fs::copy(&src, sub_dir.join(variant));
                        }
                    }
                    imported.push(added);
                }
            }
            if !imported.is_empty() {
                return Ok(imported);
            }
        }
    }
    // 2. Fallback: import any *.png directly inside selected folder
    let entries = fs::read_dir(selected).map_err(|e| format!("フォルダ読込失敗: {e}"))?;
    for entry in entries.flatten().take(64) {
        let p = entry.path();
        if p.is_file()
            && p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("png"))
        {
            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("custom")
                .to_owned();
            if let Ok(bytes) = fs::read(&p)
                && let Ok(added) = add_custom_character_from_png(&stem, &stem, &bytes)
            {
                imported.push(added);
            }
        }
    }
    if imported.is_empty() {
        Err(
            "取り込めるPNG立ち絵（casts.json + chars/*/normal.png または *.png）が見つかりません。"
                .into(),
        )
    } else {
        Ok(imported)
    }
}

fn preferences_path() -> PathBuf {
    app_data_dir().join("assistant-preferences.json")
}

pub fn load_native_preferences(server_url: Option<&str>) -> NativePreferences {
    let mut prefs = NativePreferences::default();
    if let Ok(bytes) = fs::read(preferences_path())
        && let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(&bytes)
    {
        if let Some(v) = map.get("enabled").and_then(Value::as_bool) {
            prefs.enabled = v;
        }
        if let Some(v) = map.get("mode").and_then(Value::as_str)
            && matches!(v, "character" | "tray")
        {
            prefs.mode = v.to_owned();
        }
        if let Some(v) = map.get("appearance").and_then(Value::as_str)
            && matches!(v, "dark" | "light" | "system" | "sodashitsu")
        {
            prefs.appearance = v.to_owned();
        }
        if let Some(v) = map.get("colorTheme").and_then(Value::as_str)
            && !v.is_empty()
        {
            prefs.color_theme = v.to_owned();
        }
        if let Some(v) = map.get("windowLayer").and_then(Value::as_str)
            && matches!(v, "front" | "normal")
        {
            prefs.window_layer = v.to_owned();
        }
        if let Some(v) = map.get("characterId").and_then(Value::as_str)
            && !v.is_empty()
        {
            prefs.character_id = v.to_owned();
        }
        if let Some(v) = map.get("characterSize").and_then(Value::as_u64)
            && (64..=512).contains(&v)
        {
            prefs.character_size = v as u32;
        }
        if let Some(v) = map.get("idleFloating").and_then(Value::as_bool) {
            prefs.idle_floating = v;
        }
        if let Some(v) = map.get("iconRotation").and_then(Value::as_bool) {
            prefs.icon_rotation = v;
        }
        if let Some(v) = map.get("reducedMotion").and_then(Value::as_bool) {
            prefs.reduced_motion = v;
        }
        if let Some(v) = map.get("followSystemMotion").and_then(Value::as_bool) {
            prefs.follow_system_motion = v;
        }
        if let Some(v) = map.get("hideOnFullscreen").and_then(Value::as_bool) {
            prefs.hide_on_fullscreen = v;
        }
        if let Some(v) = map.get("quietFullscreen").and_then(Value::as_bool) {
            prefs.quiet_fullscreen = v;
        }
        if let Some(v) = map.get("mute").and_then(Value::as_bool) {
            prefs.mute = v;
        }
        if let Some(v) = map.get("remoteNotifications").and_then(Value::as_bool) {
            prefs.remote_notifications = v;
        }
        if let Some(pos) = map.get("position").and_then(Value::as_object)
            && let (Some(px), Some(py)) = (
                pos.get("x").and_then(Value::as_i64),
                pos.get("y").and_then(Value::as_i64),
            )
        {
            prefs.portrait_pos = Some((px as i32, py as i32));
        }
        if let Some(v) = map.get("serverOrigin").and_then(Value::as_str)
            && !v.is_empty()
        {
            prefs.server_url = Some(v.to_owned());
        }
        if let Some(v) = map.get("voiceEnabled").and_then(Value::as_bool) {
            prefs.voice_enabled = v;
        }
        if let Some(v) = map.get("voiceEngine").and_then(Value::as_str)
            && matches!(v, "os" | "core" | "voicevox")
        {
            prefs.voice_engine = v.to_owned();
        }
        if let Some(v) = map.get("voicevoxOrigin").and_then(Value::as_str)
            && !v.is_empty()
        {
            prefs.voicevox_origin = v.to_owned();
        }
        if let Some(v) = map.get("voicevoxStyleId").and_then(Value::as_u64)
            && let Ok(id32) = u32::try_from(v)
        {
            prefs.voicevox_style_id = id32;
        }
        if let Some(value) = map.get("voiceChoices") {
            prefs.voice_choices = serde_json::from_value(value.clone()).unwrap_or_default();
        } else if crate::windows_voice::aiv_port()
            .is_some_and(|port| prefs.voicevox_origin.ends_with(&format!(":{port}")))
        {
            prefs.voice_choices.active = Some(VoiceSource::Legacy);
        }
        if let Some(v) = map.get("voiceFollowCharacter").and_then(Value::as_bool) {
            prefs.voice_follow_character = v;
        }
        if let Some(v) = map.get("allowPluginCharacters").and_then(Value::as_bool) {
            prefs.allow_plugin_characters = v;
        }
        if let Some(v) = map.get("allowPluginViews").and_then(Value::as_bool) {
            prefs.allow_plugin_views = v;
        }
        if let Some(v) = map.get("allowPluginActions").and_then(Value::as_bool) {
            prefs.allow_plugin_actions = v;
        }
        if let Some(v) = map.get("transcriptionProvider").and_then(Value::as_str)
            && matches!(v, "agent" | "local")
        {
            prefs.transcription_provider = v.to_owned();
        }
        if let Some(v) = map.get("transcriptionEnabled").and_then(Value::as_bool) {
            prefs.transcription_enabled = v;
        }
        if let Some(v) = map.get("transcriptionOrigin").and_then(Value::as_str)
            && !v.is_empty()
        {
            prefs.transcription_origin = v.to_owned();
        }
        if let Some(v) = map.get("ocrProvider").and_then(Value::as_str)
            && matches!(v, "agent" | "local")
        {
            prefs.ocr_provider = v.to_owned();
        }
        if let Some(v) = map.get("ocrEnabled").and_then(Value::as_bool) {
            prefs.ocr_enabled = v;
        }
        if let Some(v) = map.get("ocrExecutable").and_then(Value::as_str)
            && !v.is_empty()
        {
            prefs.ocr_executable = v.to_owned();
        }
        if let Some(v) = map.get("ocrLanguage").and_then(Value::as_str)
            && !v.is_empty()
        {
            prefs.ocr_language = v.to_owned();
        }
    }
    if let Some(url) = server_url {
        prefs.server_url = Some(url.to_owned());
    }
    prefs
}

pub fn save_native_preferences(prefs: &NativePreferences) -> Result<(), String> {
    let path = preferences_path();
    let mut root = fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    root.insert("enabled".into(), json!(prefs.enabled));
    root.insert("mode".into(), json!(prefs.mode));
    root.insert("appearance".into(), json!(prefs.appearance));
    root.insert("colorTheme".into(), json!(prefs.color_theme));
    root.insert("windowLayer".into(), json!(prefs.window_layer));
    root.insert("characterId".into(), json!(prefs.character_id));
    root.insert("characterSize".into(), json!(prefs.character_size));
    root.insert("idleFloating".into(), json!(prefs.idle_floating));
    root.insert("iconRotation".into(), json!(prefs.icon_rotation));
    root.insert("reducedMotion".into(), json!(prefs.reduced_motion));
    root.insert(
        "followSystemMotion".into(),
        json!(prefs.follow_system_motion),
    );
    root.insert("hideOnFullscreen".into(), json!(prefs.hide_on_fullscreen));
    root.insert("quietFullscreen".into(), json!(prefs.quiet_fullscreen));
    root.insert("mute".into(), json!(prefs.mute));
    root.insert(
        "remoteNotifications".into(),
        json!(prefs.remote_notifications),
    );
    if let Some((px, py)) = prefs.portrait_pos {
        root.insert("position".into(), json!({ "x": px, "y": py }));
    }
    root.insert("voiceEnabled".into(), json!(prefs.voice_enabled));
    root.insert("voiceEngine".into(), json!(prefs.voice_engine));
    root.insert("voicevoxOrigin".into(), json!(prefs.voicevox_origin));
    root.insert("voicevoxStyleId".into(), json!(prefs.voicevox_style_id));
    root.insert("voiceChoices".into(), json!(prefs.voice_choices));
    root.insert(
        "voiceFollowCharacter".into(),
        json!(prefs.voice_follow_character),
    );
    root.insert(
        "allowPluginCharacters".into(),
        json!(prefs.allow_plugin_characters),
    );
    root.insert("allowPluginViews".into(), json!(prefs.allow_plugin_views));
    root.insert(
        "allowPluginActions".into(),
        json!(prefs.allow_plugin_actions),
    );
    root.insert(
        "transcriptionProvider".into(),
        json!(prefs.transcription_provider),
    );
    root.insert(
        "transcriptionEnabled".into(),
        json!(prefs.transcription_enabled),
    );
    root.insert(
        "transcriptionOrigin".into(),
        json!(prefs.transcription_origin),
    );
    root.insert("ocrProvider".into(), json!(prefs.ocr_provider));
    root.insert("ocrEnabled".into(), json!(prefs.ocr_enabled));
    root.insert("ocrExecutable".into(), json!(prefs.ocr_executable));
    root.insert("ocrLanguage".into(), json!(prefs.ocr_language));
    if let Some(url) = &prefs.server_url {
        root.insert("serverOrigin".into(), json!(url));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("設定ディレクトリ作成失敗: {e}"))?;
    }
    let bytes = serde_json::to_vec_pretty(&Value::Object(root)).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes).map_err(|e| format!("設定一時保存失敗: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("設定保存失敗: {e}"))
}

fn captain_name(character_id: &str) -> String {
    if let Some(custom) = custom_character_name(character_id) {
        return custom;
    }
    match character_id {
        "captain-male" => "男性船長",
        "captain-robot" => "ロボット船長",
        "sodashitsu-icon" => "操舵室アイコン",
        _ => "女性船長",
    }
    .to_owned()
}

fn png_bytes_for(character_id: &str) -> &'static [u8] {
    match character_id {
        "captain-male" => PNG_MALE,
        "captain-robot" => PNG_ROBOT,
        _ => PNG_FEMALE,
    }
}

fn dist_point_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let len2 = abx * abx + aby * aby;
    let t = if len2 > 0.0 {
        (((px - ax) * abx + (py - ay) * aby) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let cx = ax + abx * t;
    let cy = ay + aby * t;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

/// Renders `sodashitsu-icon.svg` mathematically at `size x size` (straight RGBA8),
/// optionally rotated around center by `angle_rad`.
pub fn render_sodashitsu_icon_rgba(size: u32, angle_rad: f32) -> Vec<u8> {
    let n = size.max(1);
    let mut out = vec![0u8; (n * n * 4) as usize];
    let scale = 64.0 / n as f32;
    let px_unit = scale;
    let (sin_a, cos_a) = (-angle_rad).sin_cos();

    let blend_over = |dst: &mut [f32; 4], c: [u8; 3], cov: f32| {
        let sa = cov.clamp(0.0, 1.0);
        if sa <= 0.0 {
            return;
        }
        let inv = 1.0 - sa;
        dst[0] = c[0] as f32 * sa + dst[0] * inv;
        dst[1] = c[1] as f32 * sa + dst[1] * inv;
        dst[2] = c[2] as f32 * sa + dst[2] * inv;
        dst[3] = sa + dst[3] * inv;
    };

    let c_teal = [0x2B, 0xD1, 0xB8];
    let c_sector = [0x1D, 0x5D, 0x6E];
    let c_gold = [0xC8, 0x92, 0x3A];
    let c_hub = [0x0F, 0x22, 0x30];

    for py in 0..n {
        for px in 0..n {
            let ux = (px as f32 + 0.5) * scale - 32.0;
            let uy = (py as f32 + 0.5) * scale - 32.0;
            let rx = ux * cos_a - uy * sin_a;
            let ry = ux * sin_a + uy * cos_a;
            let vx = rx + 32.0;
            let vy = ry + 32.0;
            let r = (rx * rx + ry * ry).sqrt();

            let mut acc = [0.0f32; 4]; // premultiplied RGBA (rgb in 0..255, a in 0..1)

            // 1. Ring sectors between r=9 and r=23
            let d_ring = (r - 23.0).max(9.0 - r);
            let cov_ring = (0.5 - d_ring / px_unit).clamp(0.0, 1.0);
            if cov_ring > 0.0 {
                // Top-right 45deg sector (from 12 o'clock to 1:30): rx >= 0, ry <= 0, rx <= -ry
                let in_accent = rx >= 0.0 && ry <= 0.0 && rx <= -ry;
                blend_over(
                    &mut acc,
                    if in_accent { c_teal } else { c_sector },
                    cov_ring,
                );
            }

            // 2. 4 gold wheel spokes (stroke-width 3, round caps)
            let d_spokes = dist_point_to_segment(vx, vy, 32.0, 3.0, 32.0, 61.0)
                .min(dist_point_to_segment(vx, vy, 3.0, 32.0, 61.0, 32.0))
                .min(dist_point_to_segment(vx, vy, 11.5, 11.5, 52.5, 52.5))
                .min(dist_point_to_segment(vx, vy, 52.5, 11.5, 11.5, 52.5))
                - 1.5;
            let cov_spokes = (0.5 - d_spokes / px_unit).clamp(0.0, 1.0);
            if cov_spokes > 0.0 {
                blend_over(&mut acc, c_gold, cov_spokes);
            }

            // 3. Outer gold circle (r=23, stroke-width=4)
            let d_outer_stroke = (r - 23.0).abs() - 2.0;
            let cov_outer = (0.5 - d_outer_stroke / px_unit).clamp(0.0, 1.0);
            if cov_outer > 0.0 {
                blend_over(&mut acc, c_gold, cov_outer);
            }

            // 4. Center hub fill (r=9.5, #0f2230) + gold border (stroke-width=2.6)
            let cov_hub = (0.5 - (r - 9.5) / px_unit).clamp(0.0, 1.0);
            if cov_hub > 0.0 {
                blend_over(&mut acc, c_hub, cov_hub);
            }
            let d_hub_stroke = (r - 9.5).abs() - 1.3;
            let cov_hub_stroke = (0.5 - d_hub_stroke / px_unit).clamp(0.0, 1.0);
            if cov_hub_stroke > 0.0 {
                blend_over(&mut acc, c_gold, cov_hub_stroke);
            }

            // 5. Center `>_` prompt (#2bd1b8, stroke-width 2.2)
            let d_prompt = dist_point_to_segment(vx, vy, 27.8, 28.3, 31.0, 31.3)
                .min(dist_point_to_segment(vx, vy, 31.0, 31.3, 27.8, 34.3))
                .min(dist_point_to_segment(vx, vy, 32.3, 35.0, 36.5, 35.0))
                - 1.1;
            let cov_prompt = (0.5 - d_prompt / px_unit).clamp(0.0, 1.0);
            if cov_prompt > 0.0 {
                blend_over(&mut acc, c_teal, cov_prompt);
            }

            let idx = ((py * n + px) * 4) as usize;
            if acc[3] > 0.001 {
                out[idx] = (acc[0] / acc[3]).round().clamp(0.0, 255.0) as u8;
                out[idx + 1] = (acc[1] / acc[3]).round().clamp(0.0, 255.0) as u8;
                out[idx + 2] = (acc[2] / acc[3]).round().clamp(0.0, 255.0) as u8;
                out[idx + 3] = (acc[3] * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// Decoded RGBA8 thumbnail scaled to fit `(max_w, max_h)` preserving aspect ratio.
fn decode_portrait_thumb(
    character_id: &str,
    max_w: u32,
    max_h: u32,
) -> Option<(u32, u32, Vec<u8>)> {
    if character_id == "sodashitsu-icon" {
        let side = max_w.min(max_h).max(16);
        return Some((side, side, render_sodashitsu_icon_rgba(side, 0.0)));
    }
    let owned_bytes = custom_character_png_bytes(character_id);
    let png_slice: &[u8] = owned_bytes
        .as_deref()
        .unwrap_or_else(|| png_bytes_for(character_id));
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_slice));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let src_w = info.width;
    let src_h = info.height;
    let bpp = match info.color_type {
        png::ColorType::Rgba => 4usize,
        png::ColorType::Rgb => 3usize,
        _ => return None,
    };
    let scale = (max_w as f32 / src_w as f32).min(max_h as f32 / src_h as f32);
    let dst_w = ((src_w as f32 * scale).round() as u32).max(1);
    let dst_h = ((src_h as f32 * scale).round() as u32).max(1);
    let mut out = vec![0u8; (dst_w * dst_h * 4) as usize];
    for dy in 0..dst_h {
        let sy = (dy as f32 * src_h as f32 / dst_h as f32).min((src_h - 1) as f32) as u32;
        for dx in 0..dst_w {
            let sx = (dx as f32 * src_w as f32 / dst_w as f32).min((src_w - 1) as f32) as u32;
            let si = ((sy * src_w + sx) as usize) * bpp;
            let di = ((dy * dst_w + dx) as usize) * 4;
            out[di] = buf[si];
            out[di + 1] = buf[si + 1];
            out[di + 2] = buf[si + 2];
            out[di + 3] = if bpp == 4 { buf[si + 3] } else { 255 };
        }
    }
    Some((dst_w, dst_h, out))
}

// ============================================================================
// Anti-Aliased Premultiplied BGRA Canvas
// ============================================================================

struct Canvas {
    w: i32,
    h: i32,
    /// Premultiplied BGRA (Win32 DIB format, top-down).
    pixels: Vec<u8>,
}

impl Canvas {
    fn new(w: i32, h: i32) -> Self {
        Self {
            w,
            h,
            pixels: vec![0u8; (w * h * 4) as usize],
        }
    }

    #[inline]
    fn blend_pixel(&mut self, x: i32, y: i32, rgba: [u8; 4], cov: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || cov <= 0.0 {
            return;
        }
        let sa = (rgba[3] as f32 / 255.0) * cov.clamp(0.0, 1.0);
        if sa <= 0.0 {
            return;
        }
        let idx = ((y * self.w + x) * 4) as usize;
        let inv = 1.0 - sa;
        let db = self.pixels[idx] as f32;
        let dg = self.pixels[idx + 1] as f32;
        let dr = self.pixels[idx + 2] as f32;
        let da = self.pixels[idx + 3] as f32;

        let ob = rgba[2] as f32 * sa + db * inv;
        let og = rgba[1] as f32 * sa + dg * inv;
        let or = rgba[0] as f32 * sa + dr * inv;
        let oa = sa * 255.0 + da * inv;

        self.pixels[idx] = ob.round().clamp(0.0, 255.0) as u8;
        self.pixels[idx + 1] = og.round().clamp(0.0, 255.0) as u8;
        self.pixels[idx + 2] = or.round().clamp(0.0, 255.0) as u8;
        self.pixels[idx + 3] = oa.round().clamp(0.0, 255.0) as u8;
    }

    /// Signed distance function for a rounded rectangle centered at `(cx, cy)` with half-extents `(hx, hy)` and corner radius `r`.
    #[inline]
    fn sd_rounded_rect(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
        let qx = (px - cx).abs() - hx + r;
        let qy = (py - cy).abs() - hy + r;
        let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
        let inside = qx.max(qy).min(0.0);
        outside + inside - r
    }

    fn fill_rounded_rect(&mut self, x: i32, y: i32, w: i32, h: i32, radius: f32, rgba: [u8; 4]) {
        if w <= 0 || h <= 0 {
            return;
        }
        let r = radius.min(w as f32 * 0.5).min(h as f32 * 0.5);
        let cx = x as f32 + w as f32 * 0.5;
        let cy = y as f32 + h as f32 * 0.5;
        let hx = w as f32 * 0.5;
        let hy = h as f32 * 0.5;
        let x0 = (x - 1).max(0);
        let y0 = (y - 1).max(0);
        let x1 = (x + w + 1).min(self.w);
        let y1 = (y + h + 1).min(self.h);
        for py in y0..y1 {
            for px in x0..x1 {
                let d = Self::sd_rounded_rect(px as f32 + 0.5, py as f32 + 0.5, cx, cy, hx, hy, r);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(px, py, rgba, cov);
                }
            }
        }
    }

    fn stroke_rounded_rect(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        radius: f32,
        stroke_w: f32,
        rgba: [u8; 4],
    ) {
        if w <= 0 || h <= 0 || stroke_w <= 0.0 {
            return;
        }
        let r = radius.min(w as f32 * 0.5).min(h as f32 * 0.5);
        let cx = x as f32 + w as f32 * 0.5;
        let cy = y as f32 + h as f32 * 0.5;
        let hx = w as f32 * 0.5;
        let hy = h as f32 * 0.5;
        let x0 = (x - 2).max(0);
        let y0 = (y - 2).max(0);
        let x1 = (x + w + 2).min(self.w);
        let y1 = (y + h + 2).min(self.h);
        for py in y0..y1 {
            for px in x0..x1 {
                let d_outer =
                    Self::sd_rounded_rect(px as f32 + 0.5, py as f32 + 0.5, cx, cy, hx, hy, r);
                let d_inner = d_outer + stroke_w;
                let cov_outer = (0.5 - d_outer).clamp(0.0, 1.0);
                let cov_inner = (0.5 - d_inner).clamp(0.0, 1.0);
                let cov = (cov_outer - cov_inner).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(px, py, rgba, cov);
                }
            }
        }
    }

    /// Draws the speech-bubble bottom-right diamond tail matching `.speech-tail` in `style.css`.
    fn draw_speech_tail(
        &mut self,
        center_x: f32,
        card_bottom_y: f32,
        half_diag: f32,
        border_w: f32,
        bg: [u8; 4],
        gold: [u8; 4],
    ) {
        let x0 = ((center_x - half_diag - 3.0).floor() as i32).max(0);
        let x1 = ((center_x + half_diag + 3.0).ceil() as i32).min(self.w);
        let y0 = ((card_bottom_y - border_w - 2.0).floor() as i32).max(0);
        let y1 = ((card_bottom_y + half_diag + 3.0).ceil() as i32).min(self.h);

        let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                // Rotated diamond centered at (center_x, card_bottom_y - 1.0)
                let dx = (fx - center_x).abs();
                let dy = fy - (card_bottom_y - 1.0);
                if dy < -border_w {
                    continue;
                }
                // Distance to the two lower angled edges: (dx + dy) <= half_diag
                let d_edge = (dx + dy - half_diag) * inv_sqrt2;
                let cov_outer = (0.5 - d_edge).clamp(0.0, 1.0);
                if cov_outer <= 0.0 {
                    continue;
                }
                let d_inner = d_edge + border_w;
                let cov_inner = (0.5 - d_inner).clamp(0.0, 1.0);
                if dy < 0.0 {
                    // Seam over the card's bottom gold border: fill interior with bg to open the mouth
                    if cov_inner > 0.0 {
                        self.blend_pixel(px, py, bg, cov_inner);
                    }
                } else {
                    // Below card bottom: draw gold edge and bg fill
                    if cov_inner > 0.0 {
                        self.blend_pixel(px, py, bg, cov_inner);
                    }
                    let stroke_cov = (cov_outer - cov_inner).clamp(0.0, 1.0);
                    if stroke_cov > 0.0 {
                        self.blend_pixel(px, py, gold, stroke_cov);
                    }
                }
            }
        }
    }

    fn blit_rgba(&mut self, dst_x: i32, dst_y: i32, src_w: u32, src_h: u32, src: &[u8]) {
        for sy in 0..src_h {
            let py = dst_y + sy as i32;
            if py < 0 || py >= self.h {
                continue;
            }
            for sx in 0..src_w {
                let px = dst_x + sx as i32;
                if px < 0 || px >= self.w {
                    continue;
                }
                let si = ((sy * src_w + sx) * 4) as usize;
                let rgba = [src[si], src[si + 1], src[si + 2], src[si + 3]];
                if rgba[3] > 0 {
                    self.blend_pixel(px, py, rgba, 1.0);
                }
            }
        }
    }
}

struct TextDraw {
    text: String,
    rect: HitRect,
    color: [u8; 4],
    font_size: i32,
    bold: bool,
    flags: u32,
}

fn create_ui_font(size: i32, bold: bool) -> HFONT {
    let face = wide("Yu Gothic UI");
    unsafe {
        CreateFontW(
            -size,
            0,
            0,
            0,
            if bold { FW_SEMIBOLD } else { FW_NORMAL } as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            FF_SWISS as u32,
            face.as_ptr(),
        )
    }
}

fn measure_wrapped_height(text: &str, width: i32, font_size: i32, bold: bool) -> i32 {
    if width <= 4 {
        return font_size + 4;
    }
    unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let font = create_ui_font(font_size, bold);
        let old = SelectObject(dc, font);
        let wtext = wide(text);
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: 0,
        };
        DrawTextW(
            dc,
            wtext.as_ptr(),
            (wtext.len().saturating_sub(1)) as i32,
            &mut rc,
            DT_LEFT | DT_WORDBREAK | DT_NOPREFIX | DT_CALCRECT,
        );
        SelectObject(dc, old);
        DeleteObject(font);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        (rc.bottom - rc.top).max(font_size + 4)
    }
}

fn scroll_y_from_pointer(y: i32, track: HitRect, thumb_h: i32, max_scroll: i32) -> i32 {
    if max_scroll <= 0 {
        return 0;
    }
    let travel = (track.h - thumb_h).max(1);
    let rel = (y - track.y - thumb_h / 2).clamp(0, travel);
    ((rel as f32 / travel as f32) * max_scroll as f32).round() as i32
}

fn dpi_scale(hwnd: HWND) -> f32 {
    let dpi = if !hwnd.is_null() {
        unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd) }
    } else {
        unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForSystem() }
    };
    if dpi >= 96 {
        (dpi as f32 / 96.0).clamp(1.0, 4.0)
    } else {
        1.0
    }
}

fn dip_to_px(v: i32, scale: f32) -> i32 {
    ((v as f32) * scale).round() as i32
}

fn px_to_dip(v: i32, scale: f32) -> i32 {
    ((v as f32) / scale).round() as i32
}

fn upscale_bgra_bilinear(src: &[u8], sw: i32, sh: i32, dw: i32, dh: i32) -> Vec<u8> {
    let mut dst = vec![0u8; (dw * dh * 4) as usize];
    if sw <= 0 || sh <= 0 || dw <= 0 || dh <= 0 {
        return dst;
    }
    let sx_ratio = sw as f32 / dw as f32;
    let sy_ratio = sh as f32 / dh as f32;
    for dy in 0..dh {
        let fy = ((dy as f32 + 0.5) * sy_ratio - 0.5).clamp(0.0, (sh - 1) as f32);
        let y0 = fy.floor() as i32;
        let y1 = (y0 + 1).min(sh - 1);
        let wy = fy - y0 as f32;
        let wy0 = 1.0 - wy;
        for dx in 0..dw {
            let fx = ((dx as f32 + 0.5) * sx_ratio - 0.5).clamp(0.0, (sw - 1) as f32);
            let x0 = fx.floor() as i32;
            let x1 = (x0 + 1).min(sw - 1);
            let wx = fx - x0 as f32;
            let wx0 = 1.0 - wx;
            let i00 = ((y0 * sw + x0) * 4) as usize;
            let i10 = ((y0 * sw + x1) * 4) as usize;
            let i01 = ((y1 * sw + x0) * 4) as usize;
            let i11 = ((y1 * sw + x1) * 4) as usize;
            let o = ((dy * dw + dx) * 4) as usize;
            for c in 0..4 {
                let top = src[i00 + c] as f32 * wx0 + src[i10 + c] as f32 * wx;
                let bot = src[i01 + c] as f32 * wx0 + src[i11 + c] as f32 * wx;
                dst[o + c] = (top * wy0 + bot * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    dst
}

/// Uploads `canvas` + `texts` to a `WS_EX_LAYERED` window via `UpdateLayeredWindow`,
/// scaling to the window's OS DPI factor with crisp native physical-DPI text rendering.
unsafe fn present_layered(hwnd: HWND, canvas: &Canvas, texts: &[TextDraw], clip: Option<HitRect>) {
    let scale = dpi_scale(hwnd);
    let pw = dip_to_px(canvas.w, scale).max(1);
    let ph = dip_to_px(canvas.h, scale).max(1);
    let scaled_buf;
    let src_pixels: &[u8] = if (scale - 1.0).abs() < 0.01 && pw == canvas.w && ph == canvas.h {
        &canvas.pixels
    } else {
        scaled_buf = upscale_bgra_bilinear(&canvas.pixels, canvas.w, canvas.h, pw, ph);
        &scaled_buf
    };

    let screen_dc = unsafe { GetDC(null_mut()) };
    let mem_dc = unsafe { CreateCompatibleDC(screen_dc) };
    let mut bmi: BITMAPINFO = unsafe { zeroed() };
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = pw;
    bmi.bmiHeader.biHeight = -ph;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    let mut bits: *mut core::ffi::c_void = null_mut();
    let hbmp =
        unsafe { CreateDIBSection(screen_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
    if hbmp.is_null() || bits.is_null() {
        unsafe {
            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);
        }
        return;
    }

    let len = src_pixels.len();
    // Snapshot alpha before GDI DrawTextW (which zeros alpha on drawn glyphs).
    let saved_alpha: Vec<u8> = src_pixels.chunks_exact(4).map(|p| p[3]).collect();

    unsafe {
        std::ptr::copy_nonoverlapping(src_pixels.as_ptr(), bits.cast::<u8>(), len);
        let old_bmp = SelectObject(mem_dc, hbmp);
        SetBkMode(mem_dc, TRANSPARENT as i32);

        for item in texts {
            if let Some(c) = clip {
                if item.rect.y + item.rect.h <= c.y || item.rect.y >= c.y + c.h {
                    continue;
                }
            }
            let saved_dc = windows_sys::Win32::Graphics::Gdi::SaveDC(mem_dc);
            if let Some(c) = clip {
                windows_sys::Win32::Graphics::Gdi::IntersectClipRect(
                    mem_dc,
                    dip_to_px(c.x, scale),
                    dip_to_px(c.y, scale),
                    dip_to_px(c.x + c.w, scale),
                    dip_to_px(c.y + c.h, scale),
                );
            }
            let font = create_ui_font(dip_to_px(item.font_size, scale).max(6), item.bold);
            let old_font = SelectObject(mem_dc, font);
            SetTextColor(mem_dc, colorref(item.color));
            let wtext = wide(&item.text);
            let mut rc = RECT {
                left: dip_to_px(item.rect.x, scale),
                top: dip_to_px(item.rect.y, scale),
                right: dip_to_px(item.rect.x + item.rect.w, scale),
                bottom: dip_to_px(item.rect.y + item.rect.h, scale),
            };
            DrawTextW(
                mem_dc,
                wtext.as_ptr(),
                (wtext.len().saturating_sub(1)) as i32,
                &mut rc,
                item.flags,
            );
            SelectObject(mem_dc, old_font);
            DeleteObject(font);
            windows_sys::Win32::Graphics::Gdi::RestoreDC(mem_dc, saved_dc);
        }

        // Restore exact alpha channel so all text inside opaque cards has alpha=255
        // while outer rounded corners and speech tail retain smooth anti-aliased alpha.
        let slice = std::slice::from_raw_parts_mut(bits.cast::<u8>(), len);
        for (px, &a) in slice.chunks_exact_mut(4).zip(saved_alpha.iter()) {
            px[3] = a;
        }

        let mut win_rect: RECT = zeroed();
        GetWindowRect(hwnd, &mut win_rect);
        let dst_pt = POINT {
            x: win_rect.left,
            y: win_rect.top,
        };
        let src_pt = POINT { x: 0, y: 0 };
        let sz = SIZE { cx: pw, cy: ph };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            hwnd, screen_dc, &dst_pt, &sz, mem_dc, &src_pt, 0, &blend, ULW_ALPHA,
        );
        SelectObject(mem_dc, old_bmp);
        DeleteObject(hbmp);
        DeleteDC(mem_dc);
        ReleaseDC(null_mut(), screen_dc);
    }
}

fn work_area_rect() -> RECT {
    let portrait_hwnd = UI.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|g| g.as_ref().map(|ui| ui.portrait_hwnd))
            .unwrap_or(null_mut())
    });
    work_area_rect_for(portrait_hwnd)
}

fn work_area_rect_for(portrait_hwnd: HWND) -> RECT {
    if !portrait_hwnd.is_null() {
        let mut mi: windows_sys::Win32::Graphics::Gdi::MONITORINFO = unsafe { zeroed() };
        mi.cbSize = std::mem::size_of::<windows_sys::Win32::Graphics::Gdi::MONITORINFO>() as u32;
        let mon = unsafe {
            windows_sys::Win32::Graphics::Gdi::MonitorFromWindow(
                portrait_hwnd,
                windows_sys::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST,
            )
        };
        if !mon.is_null()
            && unsafe { windows_sys::Win32::Graphics::Gdi::GetMonitorInfoW(mon, &mut mi) != 0 }
            && mi.rcWork.right > mi.rcWork.left
            && mi.rcWork.bottom > mi.rcWork.top
        {
            return mi.rcWork;
        }
    }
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

#[derive(Clone, Copy, Debug)]
pub struct TerminalChromeTheme {
    pub bg: [u8; 3],
    pub fg: [u8; 3],
    pub surface: [u8; 3],
    pub muted_surface: [u8; 3],
    pub strong_surface: [u8; 3],
    pub border: [u8; 3],
    pub gold: [u8; 3],
    pub line: [u8; 3],
    pub close_hover: [u8; 3],
}

pub fn current_terminal_chrome_theme() -> TerminalChromeTheme {
    let t = UI.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|ui| Theme::for_prefs(&ui.prefs))
            .unwrap_or_else(Theme::dark)
    });
    TerminalChromeTheme {
        bg: [t.bg[0], t.bg[1], t.bg[2]],
        fg: [t.fg[0], t.fg[1], t.fg[2]],
        surface: [t.surface[0], t.surface[1], t.surface[2]],
        muted_surface: [t.muted_surface[0], t.muted_surface[1], t.muted_surface[2]],
        strong_surface: [
            t.strong_surface[0],
            t.strong_surface[1],
            t.strong_surface[2],
        ],
        border: [t.border[0], t.border[1], t.border[2]],
        gold: [t.gold[0], t.gold[1], t.gold[2]],
        line: [t.line[0], t.line[1], t.line[2]],
        close_hover: [t.close_hover[0], t.close_hover[1], t.close_hover[2]],
    }
}

fn create_sodashitsu_hicon(side: u32) -> isize {
    let rgba = render_sodashitsu_icon_rgba(side, 0.0);
    let mut bgra = vec![0u8; rgba.len()];
    for (src, dst) in rgba.chunks_exact(4).zip(bgra.chunks_exact_mut(4)) {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = src[3];
    }
    unsafe {
        let screen_dc = GetDC(null_mut());
        if screen_dc.is_null() {
            return 0;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: side as i32,
                biHeight: -(side as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [zeroed()],
        };
        let mut bits: *mut std::ffi::c_void = null_mut();
        let color_bmp = CreateDIBSection(screen_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        ReleaseDC(null_mut(), screen_dc);
        if color_bmp.is_null() || bits.is_null() {
            if !color_bmp.is_null() {
                DeleteObject(color_bmp as _);
            }
            return 0;
        }
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len());
        let mask_bmp = CreateBitmap(side as i32, side as i32, 1, 1, null());
        let icon: HICON = if !mask_bmp.is_null() {
            let info = ICONINFO {
                fIcon: 1,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask_bmp,
                hbmColor: color_bmp,
            };
            let h = CreateIconIndirect(&info);
            DeleteObject(mask_bmp as _);
            h
        } else {
            null_mut()
        };
        DeleteObject(color_bmp as _);
        icon as isize
    }
}

pub(crate) fn apply_sodashitsu_window_icon(hwnd: HWND) {
    static ICONS: OnceLock<(isize, isize)> = OnceLock::new();
    let &(big, small) =
        ICONS.get_or_init(|| (create_sodashitsu_hicon(64), create_sodashitsu_hicon(32)));
    unsafe {
        if big != 0 {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as WPARAM, big as LPARAM);
        }
        if small != 0 {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, small as LPARAM);
        }
    }
}

pub(crate) fn open_sodashitsu_webview_or_browser(url: &str) {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let webview = dir.join("soda-desktop-webview.exe");
        if webview.is_file() {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            if std::process::Command::new(&webview)
                .env_remove("SODA_AIV_TOKEN")
                .args(["--url", url])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .is_ok()
            {
                return;
            }
        }
    }
    open_url_in_browser(url);
}

pub(crate) fn open_url_in_browser(url: &str) {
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

// ============================================================================
// Single-Process Native UI Manager (Bubble + Settings + Tools)
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
enum BubbleAction {
    Close,
    ToggleMaximize,
    StopVoice,
    FocusNotices,
    ToggleNotices,
    NoticeSendKey(usize, u8), // (notice_idx, 0=Enter, 1=Esc, 2=y, 3=n)
    NoticeOpen(usize),
    ToggleAgents,
    AgentFilter(u8), // 0=all, 1=working, 2=blocked, 3=idle
    OpenAgent(usize),
    ToggleReminders,
    AckReminder(usize),
    ToggleConversation,
    Send,
    ToggleSession,
    CycleSessionKind,
    CycleSessionEffort,
    SessionStart,
    SessionStop,
    ToggleConnection,
    OpenSettings,
    OpenTools,
    OpenBrowser,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResizeEdge {
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
    NW,
}

fn cursor_for_resize(edge: ResizeEdge) -> *const u16 {
    match edge {
        ResizeEdge::N | ResizeEdge::S => IDC_SIZENS,
        ResizeEdge::E | ResizeEdge::W => IDC_SIZEWE,
        ResizeEdge::NW | ResizeEdge::SE => IDC_SIZENWSE,
        ResizeEdge::NE | ResizeEdge::SW => IDC_SIZENESW,
    }
}

fn hit_bubble_resize(x: i32, y: i32, _w: i32, h: i32) -> Option<ResizeEdge> {
    if x < 24 && y < 24 {
        Some(ResizeEdge::NW)
    } else if y < 12 {
        Some(ResizeEdge::N)
    } else if x < 12 && y < h - 16 {
        Some(ResizeEdge::W)
    } else {
        None
    }
}

fn hit_window_resize(x: i32, y: i32, w: i32, h: i32) -> Option<ResizeEdge> {
    let corner = 14;
    let edge = 8;
    let left = x < corner;
    let right = x >= w - corner;
    let top = y < corner;
    let bottom = y >= h - corner;
    if top && left {
        return Some(ResizeEdge::NW);
    }
    if top && right {
        return Some(ResizeEdge::NE);
    }
    if bottom && left {
        return Some(ResizeEdge::SW);
    }
    if bottom && right {
        return Some(ResizeEdge::SE);
    }
    if y < edge {
        return Some(ResizeEdge::N);
    }
    if y >= h - edge {
        return Some(ResizeEdge::S);
    }
    if x < edge {
        return Some(ResizeEdge::W);
    }
    if x >= w - edge {
        return Some(ResizeEdge::E);
    }
    None
}

fn compute_resized_rect(
    start: RECT,
    edge: ResizeEdge,
    dx: i32,
    dy: i32,
    min_w: i32,
    min_h: i32,
) -> RECT {
    let area = work_area_rect();
    let min_w = min_w.min((area.right - area.left).max(200));
    let min_h = min_h.min((area.bottom - area.top).max(200));
    let mut left = start.left;
    let mut right = start.right;
    let mut top = start.top;
    let mut bottom = start.bottom;
    match edge {
        ResizeEdge::N | ResizeEdge::NW | ResizeEdge::NE => {
            top = (start.top + dy).clamp(area.top, bottom - min_h);
        }
        ResizeEdge::S | ResizeEdge::SW | ResizeEdge::SE => {
            bottom = (start.bottom + dy).clamp(top + min_h, area.bottom);
        }
        _ => {}
    }
    match edge {
        ResizeEdge::W | ResizeEdge::NW | ResizeEdge::SW => {
            left = (start.left + dx).clamp(area.left, right - min_w);
        }
        ResizeEdge::E | ResizeEdge::NE | ResizeEdge::SE => {
            right = (start.right + dx).clamp(left + min_w, area.right);
        }
        _ => {}
    }
    RECT {
        left,
        top,
        right,
        bottom,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsAction {
    Close,
    Minimize,
    ToggleMaximize,
    ToggleEnabled,
    ModeCharacter,
    ModeTray,
    ThemeDark,
    ThemeLight,
    ThemeSystem,
    ThemeSoda,
    ColorThemePrev,
    ColorThemeNext,
    CharFemale,
    CharMale,
    CharRobot,
    CharSodaIcon,
    CharCustomPrev,
    CharCustomNext,
    ImportPng,
    ImportFolder,
    RemoveCustomChar,
    SizeDec,
    SizeSmall,
    SizeMedium,
    SizeLarge,
    SizeInc,
    ToggleFloating,
    ToggleIconRotation,
    ToggleReducedMotion,
    ToggleFollowSystemMotion,
    ToggleQuietFullscreen,
    ToggleHideFullscreen,
    ToggleMute,
    ToggleRemoteNotifications,
    ResetPosition,
    VoiceOff,
    VoiceOs,
    VoiceCore,
    VoiceVoicevox,
    VoicePort50021,
    VoicePort50022,
    VoicePort50121,
    VoicePortAiv,
    VoiceSource(VoiceSource),
    VoiceFetchSpeakers,
    VoiceSpeakerPrev,
    VoiceSpeakerNext,
    VoiceTestSpeak,
    VoiceStop,
    ToggleVoiceFollowChar,
    TogglePluginChars,
    TogglePluginViews,
    TogglePluginActions,
    ToggleTranscriptionEnabled,
    TranscriptionAgent,
    TranscriptionLocal,
    ToggleOcrEnabled,
    OcrLocal,
    OcrAgent,
    CycleOcrLang,
    PasteServerUrl,
    OpenBrowser,
    LayerFront,
    LayerNormal,
    Save,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToolsAction {
    Close,
    Minimize,
    ToggleMaximize,
    OpenBrowser,
    OpenSettings,
    OpenBubble,
    LoadClipboard,
    SummarizeToChat,
    TranslateEnToChat,
    TranslateJaToChat,
    SpeakClipboard,
    StopVoice,
    ToggleRecord,
    CaptureScreen,
    CaptureOcr,
    OcrToChat,
    OpenNotes,
    AddReminderMins(u64),
    AckReminder(usize),
    RefreshLive,
}

struct BubbleState {
    hwnd: HWND,
    edit_host: HWND,
    edit_ctrl: HWND,
    edit_font: HFONT,
    edit_bg_brush: HBRUSH,
    width: i32,
    height: i32,
    normal_width: i32,
    normal_height: i32,
    maximized: bool,
    scroll_y: i32,
    max_scroll: i32,
    scrollbar_track: Option<(HitRect, i32)>,
    scrollbar_dragging: bool,
    notices_open: bool,
    agents_open: bool,
    agent_filter: u8, // 0=all, 1=working, 2=blocked, 3=idle
    reminders_open: bool,
    conversation_open: bool,
    session_open: bool,
    session_kind_idx: usize,
    session_effort_idx: usize,
    connection_open: bool,
    messages: Vec<ChatMessage>,
    status_text: String,
    hits: Vec<(HitRect, BubbleAction)>,
    hover: Option<BubbleAction>,
    input_rect_in_win: Option<HitRect>,
    resizing: Option<ResizeEdge>,
    resize_start_cursor: POINT,
    resize_start_rect: RECT,
}

struct SettingsState {
    hwnd: HWND,
    width: i32,
    height: i32,
    scroll_y: i32,
    max_scroll: i32,
    scrollbar_track: Option<(HitRect, i32)>,
    scrollbar_dragging: bool,
    draft: NativePreferences,
    custom_chars: Vec<CustomCharacter>,
    voicevox_speakers: Vec<ExternalSpeaker>,
    status_text: String,
    hits: Vec<(HitRect, SettingsAction)>,
    hover: Option<SettingsAction>,
    dragging: bool,
    drag_start_cursor: POINT,
    drag_start_win: POINT,
    resizing: Option<ResizeEdge>,
    resize_start_rect: RECT,
}

impl SettingsState {
    fn select_engine(&mut self, source: VoiceSource) {
        let prefs = &mut self.draft;
        let choices = &mut prefs.voice_choices;
        choices.remember(&prefs.voicevox_origin, prefs.voicevox_style_id);
        if let Some(id) = choices.select(&prefs.voicevox_origin, source, &self.voicevox_speakers) {
            prefs.voicevox_style_id = id;
            self.status_text = format!("{} の話者を選んでください。", source.label());
        } else {
            self.status_text = "このエンジンの話者がありません。".to_owned();
        }
    }
}

struct ToolsState {
    hwnd: HWND,
    width: i32,
    height: i32,
    scroll_y: i32,
    max_scroll: i32,
    scrollbar_track: Option<(HitRect, i32)>,
    scrollbar_dragging: bool,
    working_text: String,
    status_text: String,
    hits: Vec<(HitRect, ToolsAction)>,
    hover: Option<ToolsAction>,
    dragging: bool,
    drag_start_cursor: POINT,
    drag_start_win: POINT,
    resizing: Option<ResizeEdge>,
    resize_start_rect: RECT,
}

struct UiManager {
    portrait_hwnd: HWND,
    prefs: NativePreferences,
    bubble: Option<BubbleState>,
    settings: Option<SettingsState>,
    tools: Option<ToolsState>,
    on_prefs_applied: Option<fn(&NativePreferences)>,
}

thread_local! {
    static UI: RefCell<Option<UiManager>> = const { RefCell::new(None) };
}

pub fn init_ui_manager(
    portrait_hwnd: HWND,
    character: &str,
    topmost: bool,
    server_url: Option<&str>,
    on_prefs_applied: fn(&NativePreferences),
) {
    let mut prefs = load_native_preferences(server_url);
    if character != "default" && !character.is_empty() {
        prefs.character_id = character.to_owned();
    }
    prefs.window_layer = if topmost { "front" } else { "normal" }.to_owned();
    UI.with(|cell| {
        *cell.borrow_mut() = Some(UiManager {
            portrait_hwnd,
            prefs,
            bubble: None,
            settings: None,
            tools: None,
            on_prefs_applied: Some(on_prefs_applied),
        });
    });
}

pub fn sync_character_from_tray(character: &str) {
    UI.with(|cell| {
        if let Some(ui) = cell.borrow_mut().as_mut() {
            ui.prefs.character_id = character.to_owned();
            let _ = save_native_preferences(&ui.prefs);
        }
    });
    redraw_bubble();
    redraw_settings();
}

pub fn sync_topmost_from_tray(topmost: bool) {
    UI.with(|cell| {
        if let Some(ui) = cell.borrow_mut().as_mut() {
            ui.prefs.window_layer = if topmost { "front" } else { "normal" }.to_owned();
            let _ = save_native_preferences(&ui.prefs);
            if let Some(b) = &ui.bubble {
                let z = if topmost {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                };
                unsafe {
                    SetWindowPos(
                        b.hwnd,
                        z,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                    SetWindowPos(
                        b.edit_host,
                        z,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
        }
    });
    redraw_settings();
}

pub fn on_portrait_moved() {
    reposition_bubble_above_portrait();
}

pub fn on_display_changed() {
    reposition_bubble_above_portrait();
    let (portrait_hwnd, extra_hwnds) = UI.with(|cell| {
        let guard = cell.borrow();
        let Some(ui) = guard.as_ref() else {
            return (null_mut(), Vec::new());
        };
        let mut hwnds = Vec::new();
        if let Some(s) = ui.settings.as_ref() {
            hwnds.push(s.hwnd);
        }
        if let Some(t) = ui.tools.as_ref() {
            hwnds.push(t.hwnd);
        }
        (ui.portrait_hwnd, hwnds)
    });
    let area = work_area_rect_for(portrait_hwnd);
    let area_w = (area.right - area.left).max(1);
    let area_h = (area.bottom - area.top).max(1);

    // Clamp open tools/settings windows into the active monitor work area.
    for hwnd in extra_hwnds {
        if hwnd.is_null() || unsafe { IsWindow(hwnd) == 0 } {
            continue;
        }
        let mut r: RECT = unsafe { zeroed() };
        if unsafe { GetWindowRect(hwnd, &mut r) } == 0 {
            continue;
        }
        let w = (r.right - r.left).min(area_w).max(1);
        let h = (r.bottom - r.top).min(area_h).max(1);
        let nx = r.left.clamp(area.left, (area.right - w).max(area.left));
        let ny = r.top.clamp(area.top, (area.bottom - h).max(area.top));
        if nx != r.left || ny != r.top || w != (r.right - r.left) || h != (r.bottom - r.top) {
            unsafe {
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    nx,
                    ny,
                    w,
                    h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }

    // Reposition active notice popup next to the portrait inside the new work area.
    let notice_hwnd = NOTICE_POPUP.with(|cell| cell.borrow().as_ref().map(|n| n.hwnd));
    if let Some(nh) = notice_hwnd
        && !nh.is_null()
        && unsafe { IsWindow(nh) != 0 }
    {
        let mut nr: RECT = unsafe { zeroed() };
        let mut pr: RECT = unsafe { zeroed() };
        if unsafe { GetWindowRect(nh, &mut nr) } != 0 {
            let pw = (nr.right - nr.left).min(area_w).max(1);
            let ph = (nr.bottom - nr.top).min(area_h).max(1);
            let scale = dpi_scale(portrait_hwnd);
            let (nx, ny) = if !portrait_hwnd.is_null()
                && unsafe { GetWindowRect(portrait_hwnd, &mut pr) != 0 }
            {
                (
                    (pr.left - pw - dip_to_px(4, scale))
                        .clamp(area.left, (area.right - pw).max(area.left)),
                    (pr.top + ((pr.bottom - pr.top) - ph) / 2)
                        .clamp(area.top, (area.bottom - ph).max(area.top)),
                )
            } else {
                (
                    nr.left.clamp(area.left, (area.right - pw).max(area.left)),
                    nr.top.clamp(area.top, (area.bottom - ph).max(area.top)),
                )
            };
            unsafe {
                SetWindowPos(
                    nh,
                    null_mut(),
                    nx,
                    ny,
                    pw,
                    ph,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }
}

pub fn shutdown_all_windows() {
    let hwnds: Vec<HWND> = UI.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(ui) = guard.as_mut() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(b) = ui.bubble.take() {
            out.push(b.edit_host);
            out.push(b.hwnd);
            if !b.edit_font.is_null() {
                unsafe { DeleteObject(b.edit_font) };
            }
            if !b.edit_bg_brush.is_null() {
                unsafe { DeleteObject(b.edit_bg_brush) };
            }
        }
        if let Some(s) = ui.settings.take() {
            out.push(s.hwnd);
        }
        if let Some(t) = ui.tools.take() {
            out.push(t.hwnd);
        }
        out
    });
    if let Some(nh) = NOTICE_POPUP.with(|cell| cell.borrow_mut().take().map(|n| n.hwnd)) {
        unsafe {
            if IsWindow(nh) != 0 {
                DestroyWindow(nh);
            }
        }
    }
    if let Some(notes_h) = NOTES_WIN.with(|cell| cell.borrow().as_ref().map(|n| n.hwnd)) {
        unsafe {
            if IsWindow(notes_h) != 0 {
                SendMessageW(notes_h, WM_CLOSE, 0, 0);
            }
        }
    }
    for h in hwnds {
        if !h.is_null() && unsafe { IsWindow(h) != 0 } {
            unsafe { DestroyWindow(h) };
        }
    }
}

// ============================================================================
// Bubble Window (Frameless Transparent Speech Bubble Above Portrait)
// ============================================================================

fn compute_bubble_rect(
    portrait_hwnd: HWND,
    w: i32,
    h: i32,
    maximized: bool,
) -> (i32, i32, i32, i32) {
    let scale = dpi_scale(portrait_hwnd);
    let area = work_area_rect_for(portrait_hwnd);
    let area_w = (area.right - area.left).max(320);
    let area_h = (area.bottom - area.top).max(320);
    let mut pr: RECT = unsafe { zeroed() };
    let has_pr = !portrait_hwnd.is_null() && unsafe { GetWindowRect(portrait_hwnd, &mut pr) != 0 };
    let (cx, cy, cw) = if has_pr && pr.right > pr.left && pr.bottom > pr.top {
        (pr.left, pr.top, pr.right - pr.left)
    } else {
        (area.right - 240, area.bottom - 240, 240)
    };
    // Exact geometry.ts bubbleBounds: tail tip ends 8px above window bottom, 6px cap gap above portrait.
    let panel_bottom = cy + dip_to_px(2, scale);
    if maximized {
        // Match TS `main.ts:1271-1280`: expand top-left from bottom-right anchor above portrait
        let max_right = (cx + cw).clamp(area.left + 320, area.right);
        let max_bottom = panel_bottom.clamp(area.top + 320, area.bottom);
        let bw = (max_right - area.left).max(320);
        let bh = (max_bottom - area.top).max(320);
        return (area.left, area.top, bw, bh);
    }
    let bw = dip_to_px(w, scale).min(area_w);
    let bh = dip_to_px(h, scale).min(area_h);
    let x = (cx + cw - bw).clamp(area.left, area.right - bw);
    let y = (panel_bottom - bh).clamp(area.top, area.bottom - bh);
    (x, y, bw, bh)
}

pub fn toggle_bubble_window() {
    let visible = UI.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|ui| ui.bubble.as_ref())
            .map(|b| unsafe { IsWindowVisible(b.hwnd) != 0 })
            .unwrap_or(false)
    });
    if visible {
        hide_bubble_window();
    } else {
        open_bubble_window();
    }
}

pub fn hide_bubble_window() {
    let handles = UI.with(|cell| {
        let guard = cell.borrow();
        let b = guard.as_ref()?.bubble.as_ref()?;
        Some((b.edit_host, b.hwnd))
    });
    if let Some((edit_host, hwnd)) = handles {
        unsafe {
            ShowWindow(edit_host, SW_HIDE);
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

pub fn open_bubble_window() {
    // Auto-close compact notice popup when Bubble opens (matching TS `main.ts:469`).
    let notice_hwnd = NOTICE_POPUP.with(|cell| cell.borrow().as_ref().map(|n| n.hwnd));
    if let Some(nh) = notice_hwnd
        && unsafe { IsWindow(nh) != 0 }
    {
        unsafe { ShowWindow(nh, SW_HIDE) };
    }
    let already_created =
        UI.with(|cell| cell.borrow().as_ref().is_some_and(|ui| ui.bubble.is_some()));
    if !already_created {
        if create_bubble_window().is_err() {
            return;
        }
    }
    reposition_bubble_above_portrait();
    trigger_live_sync_async();
    redraw_bubble();
    let handles = UI.with(|cell| {
        let guard = cell.borrow();
        let b = guard.as_ref()?.bubble.as_ref()?;
        Some((
            b.hwnd,
            b.edit_host,
            b.edit_ctrl,
            b.input_rect_in_win.is_some(),
        ))
    });
    if let Some((hwnd, edit_host, edit_ctrl, has_input)) = handles {
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            if has_input {
                ShowWindow(edit_host, SW_SHOW);
                SetFocus(edit_ctrl);
            }
        }
    }
}

fn create_bubble_window() -> Result<(), AssistantError> {
    let (portrait_hwnd, topmost, theme) = UI.with(|cell| {
        let guard = cell.borrow();
        let ui = guard.as_ref().expect("UI manager initialized");
        (
            ui.portrait_hwnd,
            ui.prefs.window_layer == "front",
            Theme::for_prefs(&ui.prefs),
        )
    });
    let (x, y, w, h) = compute_bubble_rect(portrait_hwnd, 400, 640, false);
    let hinstance = unsafe { GetModuleHandleW(null()) };

    let class_w = wide(CLASS_BUBBLE);
    let mut wc: WNDCLASSW = unsafe { zeroed() };
    wc.lpfnWndProc = Some(bubble_wnd_proc);
    wc.hInstance = hinstance;
    wc.hCursor = unsafe { LoadCursorW(null_mut(), IDC_ARROW) };
    wc.lpszClassName = class_w.as_ptr();
    unsafe { RegisterClassW(&wc) };

    let ex_style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | if topmost { WS_EX_TOPMOST } else { 0 };
    let title_w = wide("操舵室 会話");
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            class_w.as_ptr(),
            title_w.as_ptr(),
            WS_POPUP,
            x,
            y,
            w,
            h,
            portrait_hwnd,
            null_mut(),
            hinstance,
            null(),
        )
    };
    if hwnd.is_null() {
        return Err(AssistantError::Failed(
            "bubble CreateWindowExW failed".into(),
        ));
    }

    // Owned borderless host window for the native Win32 EDIT control (full Japanese IME support).
    let host_class_w = wide(CLASS_BUBBLE_EDIT_HOST);
    let mut hwc: WNDCLASSW = unsafe { zeroed() };
    hwc.lpfnWndProc = Some(edit_host_wnd_proc);
    hwc.hInstance = hinstance;
    hwc.lpszClassName = host_class_w.as_ptr();
    unsafe { RegisterClassW(&hwc) };

    let host_ex = WS_EX_TOOLWINDOW | if topmost { WS_EX_TOPMOST } else { 0 };
    let edit_host = unsafe {
        CreateWindowExW(
            host_ex,
            host_class_w.as_ptr(),
            null(),
            WS_POPUP,
            x + 24,
            y + 300,
            260,
            52,
            hwnd,
            null_mut(),
            hinstance,
            null(),
        )
    };
    let edit_class = wide("EDIT");
    let edit_ctrl = unsafe {
        CreateWindowExW(
            0,
            edit_class.as_ptr(),
            null(),
            WS_CHILD | WS_VISIBLE | WS_VSCROLL | ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN,
            4,
            4,
            252,
            44,
            edit_host,
            null_mut(),
            hinstance,
            null(),
        )
    };
    let scale = dpi_scale(hwnd);
    let edit_font = create_ui_font(dip_to_px(14, scale), false);
    let edit_bg_brush = unsafe { CreateSolidBrush(colorref(theme.input)) };
    unsafe {
        SendMessageW(edit_ctrl, WM_SETFONT, edit_font as WPARAM, 1);
    }

    let logical_w = px_to_dip(w, scale).max(200);
    let logical_h = px_to_dip(h, scale).max(200);
    let state = BubbleState {
        hwnd,
        edit_host,
        edit_ctrl,
        edit_font,
        edit_bg_brush,
        width: logical_w,
        height: logical_h,
        normal_width: logical_w,
        normal_height: logical_h,
        maximized: false,
        scroll_y: 0,
        max_scroll: 0,
        scrollbar_track: None,
        scrollbar_dragging: false,
        notices_open: true,
        agents_open: true,
        agent_filter: 0,
        reminders_open: false,
        conversation_open: true,
        session_open: false,
        session_kind_idx: 0,
        session_effort_idx: 0,
        connection_open: false,
        messages: vec![ChatMessage {
            is_user: false,
            text: "操舵室アシスタントです。ご用件をどうぞ。".to_owned(),
        }],
        status_text: "メッセージを入力して送信できます。".to_owned(),
        hits: Vec::new(),
        hover: None,
        input_rect_in_win: None,
        resizing: None,
        resize_start_cursor: POINT { x: 0, y: 0 },
        resize_start_rect: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
    };
    UI.with(|cell| {
        if let Some(ui) = cell.borrow_mut().as_mut() {
            ui.bubble = Some(state);
        }
    });
    Ok(())
}

fn reposition_bubble_above_portrait() {
    let geom = UI.with(|cell| {
        let mut guard = cell.borrow_mut();
        let ui = guard.as_mut()?;
        let portrait_hwnd = ui.portrait_hwnd;
        let b = ui.bubble.as_mut()?;
        let (x, y, pw, ph) =
            compute_bubble_rect(portrait_hwnd, b.normal_width, b.normal_height, b.maximized);
        let scale = dpi_scale(b.hwnd);
        b.width = px_to_dip(pw, scale).max(200);
        b.height = px_to_dip(ph, scale).max(200);
        Some((
            b.hwnd,
            b.edit_host,
            b.edit_ctrl,
            b.input_rect_in_win,
            x,
            y,
            pw,
            ph,
        ))
    });
    if let Some((hwnd, edit_host, edit_ctrl, input_rect, x, y, pw, ph)) = geom {
        unsafe {
            SetWindowPos(
                hwnd,
                null_mut(),
                x,
                y,
                pw,
                ph,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        sync_edit_overlay_position_raw(hwnd, edit_host, edit_ctrl, input_rect);
    }
}

fn sync_edit_overlay_position_raw(
    hwnd: HWND,
    edit_host: HWND,
    edit_ctrl: HWND,
    input_rect_in_win: Option<HitRect>,
) {
    let visible = unsafe { IsWindowVisible(hwnd) != 0 };
    let Some(r) = input_rect_in_win else {
        unsafe { ShowWindow(edit_host, SW_HIDE) };
        return;
    };
    let scale = dpi_scale(hwnd);
    let mut wr: RECT = unsafe { zeroed() };
    unsafe { GetWindowRect(hwnd, &mut wr) };
    let sx = wr.left + dip_to_px(r.x, scale);
    let sy = wr.top + dip_to_px(r.y, scale);
    let sw = dip_to_px(r.w, scale).max(10);
    let sh = dip_to_px(r.h, scale).max(10);
    let pad = dip_to_px(4, scale).max(2);
    unsafe {
        SetWindowPos(
            edit_host,
            null_mut(),
            sx,
            sy,
            sw,
            sh,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        SetWindowPos(
            edit_ctrl,
            null_mut(),
            pad,
            pad,
            (sw - pad * 2).max(4),
            (sh - pad * 2).max(4),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        if visible {
            ShowWindow(edit_host, SW_SHOW);
        }
    }
}

fn format_markdown_display(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for (idx, line) in raw.lines().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let trimmed = line.trim_start();
        let body = if let Some(h) = trimmed
            .strip_prefix("### ")
            .or_else(|| trimmed.strip_prefix("## "))
            .or_else(|| trimmed.strip_prefix("# "))
        {
            format!("【{h}】")
        } else if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            format!("• {item}")
        } else {
            line.to_owned()
        };
        let mut chars = body.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '*' && chars.peek() == Some(&'*') {
                chars.next();
                continue;
            }
            if c == '`' {
                out.push(' ');
                continue;
            }
            out.push(c);
        }
    }
    out
}

fn redraw_bubble() {
    let overlay = UI.with(|cell| {
        let mut guard = cell.borrow_mut();
        let ui = guard.as_mut()?;
        let theme = Theme::for_prefs(&ui.prefs);
        let char_id = ui.prefs.character_id.clone();
        let b = ui.bubble.as_mut()?;

        let w = b.width;
        let h = b.height;
        let mut canvas = Canvas::new(w, h);
        let mut texts: Vec<TextDraw> = Vec::new();
        b.hits.clear();
        b.input_rect_in_win = None;

        // Card geometry matching `.bubble` (`padding: 8px 8px 20px`) & `.speech` (`border-radius: 20px`, `border: 2px solid gold`)
        let pad_x = 8;
        let pad_top = 8;
        let pad_bottom = if b.maximized { 8 } else { 20 };
        let card_x = pad_x;
        let card_y = pad_top;
        let card_w = (w - pad_x * 2).max(100);
        let card_h = (h - pad_top - pad_bottom).max(120);

        // Subtle drop shadow matching `.speech { box-shadow: 0 3px 6px #0006; }`
        canvas.fill_rounded_rect(
            card_x + 2,
            card_y + 3,
            card_w,
            card_h,
            20.0,
            [0x00, 0x00, 0x00, 0x66],
        );
        canvas.fill_rounded_rect(card_x, card_y, card_w, card_h, 20.0, theme.bg);
        canvas.stroke_rounded_rect(card_x, card_y, card_w, card_h, 20.0, 2.0, theme.gold);

        if !b.maximized {
            // Speech tail at right: 38px + 9px center offset
            let tail_cx = (w - 47) as f32;
            let card_bottom = (card_y + card_h) as f32;
            canvas.draw_speech_tail(tail_cx, card_bottom, 12.5, 2.0, theme.bg, theme.gold);
        }

        // Header (inside card: padding 14px)
        let inner_x = card_x + 14;
        let inner_w = card_w - 28;
        let header_y = card_y + 14;

        if let Some((tw, th, rgba)) = decode_portrait_thumb(&char_id, 52, 60) {
            let ox = inner_x + (52 - tw as i32) / 2;
            let oy = header_y + (60 - th as i32) / 2;
            canvas.blit_rgba(ox, oy, tw, th, &rgba);
        }

        texts.push(TextDraw {
            text: captain_name(&char_id),
            rect: HitRect {
                x: inner_x + 62,
                y: header_y + 8,
                w: inner_w - 132,
                h: 24,
            },
            color: theme.fg,
            font_size: 17,
            bold: true,
            flags: DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        });
        let live_snap = LIVE_SNAPSHOT
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .unwrap_or_default();
        let subtitle = match (&live_snap.session_kind, &live_snap.session_pane_id) {
            (Some(k), Some(pid)) if !pid.is_empty() => {
                let short: String = pid.chars().take(8).collect();
                format!("専用アシスタント・{k}・{short}")
            }
            _ => "専用アシスタント".to_owned(),
        };
        texts.push(TextDraw {
            text: subtitle,
            rect: HitRect {
                x: inner_x + 62,
                y: header_y + 34,
                w: inner_w - 132,
                h: 20,
            },
            color: theme.border,
            font_size: 13,
            bold: false,
            flags: DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        });

        // Optional `読み上げを止める` button when TTS is speaking
        if is_voice_speaking() {
            let stop_rc = HitRect {
                x: inner_x + inner_w - 154,
                y: header_y + 14,
                w: 84,
                h: 26,
            };
            canvas.fill_rounded_rect(
                stop_rc.x,
                stop_rc.y,
                stop_rc.w,
                stop_rc.h,
                6.0,
                theme.close_hover,
            );
            texts.push(TextDraw {
                text: "■ 読上げ停止".to_owned(),
                rect: stop_rc,
                color: [0xFF, 0xFF, 0xFF, 0xFF],
                font_size: 11,
                bold: true,
                flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            });
            b.hits.push((stop_rc, BubbleAction::StopVoice));
        }

        // Window controls (□ and ×)
        let close_rc = HitRect {
            x: inner_x + inner_w - 28,
            y: header_y + 14,
            w: 28,
            h: 26,
        };
        let max_rc = HitRect {
            x: close_rc.x - 32,
            y: header_y + 14,
            w: 28,
            h: 26,
        };
        if b.hover == Some(BubbleAction::ToggleMaximize) {
            canvas.fill_rounded_rect(max_rc.x, max_rc.y, max_rc.w, max_rc.h, 6.0, theme.surface);
        }
        if b.hover == Some(BubbleAction::Close) {
            canvas.fill_rounded_rect(
                close_rc.x,
                close_rc.y,
                close_rc.w,
                close_rc.h,
                6.0,
                theme.close_hover,
            );
        }
        texts.push(TextDraw {
            text: if b.maximized { "❐" } else { "□" }.to_owned(),
            rect: max_rc,
            color: theme.fg,
            font_size: 14,
            bold: false,
            flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        });
        texts.push(TextDraw {
            text: "✕".to_owned(),
            rect: close_rc,
            color: theme.fg,
            font_size: 14,
            bold: false,
            flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        });
        b.hits.push((max_rc, BubbleAction::ToggleMaximize));
        b.hits.push((close_rc, BubbleAction::Close));

        // Gold `#notification-indicator` banner below header when notices are pending
        let has_notice_banner = !live_snap.notices.is_empty();
        let banner_h = if has_notice_banner { 28 } else { 0 };
        if has_notice_banner {
            let ban_rc = HitRect {
                x: inner_x,
                y: header_y + 66,
                w: inner_w,
                h: 24,
            };
            canvas.fill_rounded_rect(
                ban_rc.x,
                ban_rc.y,
                ban_rc.w,
                ban_rc.h,
                8.0,
                theme.strong_surface,
            );
            canvas
                .stroke_rounded_rect(ban_rc.x, ban_rc.y, ban_rc.w, ban_rc.h, 8.0, 1.0, theme.gold);
            texts.push(TextDraw {
                text: format!(
                    "🔔 新しい通知・確認待ちが {} 件あります（クリックで表示）",
                    live_snap.notices.len()
                ),
                rect: HitRect {
                    x: ban_rc.x + 8,
                    y: ban_rc.y,
                    w: ban_rc.w - 16,
                    h: ban_rc.h,
                },
                color: theme.gold,
                font_size: 12,
                bold: true,
                flags: DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            });
            b.hits.push((ban_rc, BubbleAction::FocusNotices));
        }

        // Footer toolbar (fixed at bottom of card)
        let footer_h = 38;
        let footer_y = card_y + card_h - 14 - footer_h;
        let content_top = header_y + 68 + banner_h;
        let content_h = (footer_y - 8 - content_top).max(60);
        let content_w = inner_w - 12; // leave 12px for scrollbar
        let content_clip = HitRect {
            x: inner_x,
            y: content_top,
            w: content_w,
            h: content_h,
        };

        // Measure & draw scrollable sections
        let mut cy = content_top - b.scroll_y;
        let start_y = cy;

        // --- Section 0: 通知・確認待ち (`#notice-section`) ---
        if !live_snap.notices.is_empty() {
            let shown_notices = live_snap.notices.len().min(4);
            let sec0_h = if b.notices_open {
                38 + shown_notices as i32 * 74 + 8
            } else {
                36
            };
            let sec0_rc = HitRect {
                x: inner_x,
                y: cy,
                w: content_w,
                h: sec0_h,
            };
            if sec0_rc.y + sec0_rc.h > content_top && sec0_rc.y < content_top + content_h {
                canvas.fill_rounded_rect(
                    sec0_rc.x,
                    sec0_rc.y,
                    sec0_rc.w,
                    sec0_rc.h,
                    10.0,
                    theme.muted_surface,
                );
                canvas.stroke_rounded_rect(
                    sec0_rc.x, sec0_rc.y, sec0_rc.w, sec0_rc.h, 10.0, 1.0, theme.gold,
                );
                let sum_rc = HitRect {
                    x: sec0_rc.x + 10,
                    y: sec0_rc.y + 8,
                    w: sec0_rc.w - 20,
                    h: 22,
                };
                texts.push(TextDraw {
                    text: format!(
                        "{} 通知・確認待ち ({}件)",
                        if b.notices_open { "▾" } else { "▸" },
                        live_snap.notices.len()
                    ),
                    rect: sum_rc,
                    color: theme.gold,
                    font_size: 13,
                    bold: true,
                    flags: DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                });
                b.hits.push((sum_rc, BubbleAction::ToggleNotices));
                if b.notices_open {
                    for (idx, notice) in live_snap.notices.iter().take(shown_notices).enumerate() {
                        let ny = sec0_rc.y + 36 + idx as i32 * 74;
                        let item_rc = HitRect {
                            x: sec0_rc.x + 8,
                            y: ny,
                            w: sec0_rc.w - 16,
                            h: 68,
                        };
                        if item_rc.y + item_rc.h > content_top
                            && item_rc.y < content_top + content_h
                        {
                            canvas.fill_rounded_rect(
                                item_rc.x,
                                item_rc.y,
                                item_rc.w,
                                item_rc.h,
                                6.0,
                                theme.surface,
                            );
                            texts.push(TextDraw {
                                text: notice.title.clone(),
                                rect: HitRect {
                                    x: item_rc.x + 8,
                                    y: item_rc.y + 4,
                                    w: item_rc.w - 16,
                                    h: 18,
                                },
                                color: theme.fg,
                                font_size: 12,
                                bold: true,
                                flags: DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                            });
                            let body_txt = notice.summary.as_deref().unwrap_or(&notice.message);
                            texts.push(TextDraw {
                                text: body_txt.to_owned(),
                                rect: HitRect {
                                    x: item_rc.x + 8,
                                    y: item_rc.y + 22,
                                    w: item_rc.w - 16,
                                    h: 18,
                                },
                                color: theme.border,
                                font_size: 11,
                                bold: false,
                                flags: DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                            });
                            // Quick-key action buttons: Enter / Esc / y / n / 開く
                            let mut qx = item_rc.x + 8;
                            let qy = item_rc.y + 42;
                            for (lbl, key_id, bw) in [
                                ("Enter", 0u8, 46),
                                ("Esc", 1u8, 36),
                                ("y", 2u8, 26),
                                ("n", 3u8, 26),
                            ] {
                                let qrc = HitRect {
                                    x: qx,
                                    y: qy,
                                    w: bw,
                                    h: 20,
                                };
                                canvas.fill_rounded_rect(
                                    qrc.x,
                                    qrc.y,
                                    qrc.w,
                                    qrc.h,
                                    4.0,
                                    theme.strong_surface,
                                );
                                texts.push(TextDraw {
                                    text: lbl.to_owned(),
                                    rect: qrc,
                                    color: theme.fg,
                                    font_size: 11,
                                    bold: false,
                                    flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                                });
                                b.hits.push((qrc, BubbleAction::NoticeSendKey(idx, key_id)));
                                qx += bw + 4;
                            }
                            let open_rc = HitRect {
                                x: item_rc.x + item_rc.w - 58,
                                y: qy,
                                w: 50,
                                h: 20,
                            };
                            canvas.fill_rounded_rect(
                                open_rc.x,
                                open_rc.y,
                                open_rc.w,
                                open_rc.h,
                                4.0,
                                theme.button_bg,
                            );
                            texts.push(TextDraw {
                                text: "開く".to_owned(),
                                rect: open_rc,
                                color: theme.button_fg,
                                font_size: 11,
                                bold: true,
                                flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                            });
                            b.hits.push((open_rc, BubbleAction::NoticeOpen(idx)));
                        }
                    }
                }
            }
            cy += sec0_h + 10;
        }

        // --- Section 1: エージェント一覧 (`#agent-roster` with filter, state badges, clickable rows) ---
        let filtered_agents: Vec<(usize, &LiveAgentItem)> = live_snap
            .agents
            .iter()
            .enumerate()
            .filter(|(_, a)| match b.agent_filter {
                1 => a.state == "working",
                2 => a.state == "blocked",
                3 => a.state == "idle" || a.state == "done",
                _ => true,
            })
            .collect();
        let agent_rows_count = filtered_agents.len().min(8);
        let sec1_h = if b.agents_open {
            if agent_rows_count == 0 {
                104
            } else {
                68 + agent_rows_count as i32 * 24 + 8
            }
        } else {
            36
        };
        let sec1_rc = HitRect {
            x: inner_x,
            y: cy,
            w: content_w,
            h: sec1_h,
        };
        if sec1_rc.y + sec1_rc.h > content_top && sec1_rc.y < content_top + content_h {
            canvas.fill_rounded_rect(
                sec1_rc.x,
                sec1_rc.y,
                sec1_rc.w,
                sec1_rc.h,
                10.0,
                theme.muted_surface,
            );
            canvas.stroke_rounded_rect(
                sec1_rc.x, sec1_rc.y, sec1_rc.w, sec1_rc.h, 10.0, 1.0, theme.line,
            );
            let sum_rc = HitRect {
                x: sec1_rc.x + 10,
                y: sec1_rc.y + 8,
                w: sec1_rc.w - 20,
                h: 22,
            };
            texts.push(TextDraw {
                text: format!(
                    "{} エージェント・ペイン一覧（{}件・通知 {}件）",
                    if b.agents_open { "▼" } else { "▶" },
                    live_snap.agents.len(),
                    live_snap.notices.len()
                ),
                rect: sum_rc,
                color: theme.gold,
                font_size: 13,
                bold: false,
                flags: DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            });
            b.hits.push((sum_rc, BubbleAction::ToggleAgents));
            if b.agents_open {
                // State filter pills: すべて / 作業中 / 確認待ち / 待機中
                let mut fx = sec1_rc.x + 10;
                let fy = sec1_rc.y + 34;
                for (f_id, flbl, fw) in [
                    (0u8, "すべて", 50),
                    (1u8, "作業中", 50),
                    (2u8, "確認待ち", 60),
                    (3u8, "待機中", 50),
                ] {
                    let frc = HitRect {
                        x: fx,
                        y: fy,
                        w: fw,
                        h: 22,
                    };
                    let active = b.agent_filter == f_id;
                    canvas.fill_rounded_rect(
                        frc.x,
                        frc.y,
                        frc.w,
                        frc.h,
                        6.0,
                        if active {
                            theme.button_bg
                        } else {
                            theme.surface
                        },
                    );
                    texts.push(TextDraw {
                        text: flbl.to_owned(),
                        rect: frc,
                        color: if active { theme.button_fg } else { theme.fg },
                        font_size: 11,
                        bold: active,
                        flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    });
                    b.hits.push((frc, BubbleAction::AgentFilter(f_id)));
                    fx += fw + 6;
                }
                if filtered_agents.is_empty() {
                    texts.push(TextDraw {
                        text: if live_snap.connected {
                            "該当するエージェントはありません。".to_owned()
                        } else {
                            "操舵室サーバーへ接続中...".to_owned()
                        },
                        rect: HitRect {
                            x: sec1_rc.x + 10,
                            y: sec1_rc.y + 64,
                            w: sec1_rc.w - 20,
                            h: 30,
                        },
                        color: theme.border,
                        font_size: 12,
                        bold: false,
                        flags: DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
                    });
                } else {
                    for (row_i, (orig_idx, item)) in filtered_agents.iter().take(8).enumerate() {
                        let ry = sec1_rc.y + 64 + row_i as i32 * 24;
                        let row_rc = HitRect {
                            x: sec1_rc.x + 8,
                            y: ry,
                            w: sec1_rc.w - 16,
                            h: 22,
                        };
                        if b.hover == Some(BubbleAction::OpenAgent(*orig_idx)) {
                            canvas.fill_rounded_rect(
                                row_rc.x,
                                row_rc.y,
                                row_rc.w,
                                row_rc.h,
                                4.0,
                                theme.surface,
                            );
                        }
                        let (badge_txt, badge_bg, badge_fg) = match item.state.as_str() {
                            "working" => {
                                ("作業中", [0x24, 0x53, 0x4E, 0xFF], [0xB5, 0xF4, 0xDE, 0xFF])
                            }
                            "blocked" => {
                                ("確認待", [0x69, 0x56, 0x29, 0xFF], [0xFF, 0xE5, 0xA0, 0xFF])
                            }
                            "done" => ("完了", [0x24, 0x4A, 0x35, 0xFF], [0xA8, 0xF0, 0xC6, 0xFF]),
                            _ => ("待機", theme.strong_surface, theme.border),
                        };
                        let badge_rc = HitRect {
                            x: row_rc.x + 2,
                            y: ry + 2,
                            w: 44,
                            h: 18,
                        };
                        canvas.fill_rounded_rect(
                            badge_rc.x, badge_rc.y, badge_rc.w, badge_rc.h, 4.0, badge_bg,
                        );
                        texts.push(TextDraw {
                            text: badge_txt.to_owned(),
                            rect: badge_rc,
                            color: badge_fg,
                            font_size: 10,
                            bold: true,
                            flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                        });
                        texts.push(TextDraw {
                            text: item.label.clone(),
                            rect: HitRect {
                                x: row_rc.x + 52,
                                y: ry,
                                w: row_rc.w - 56,
                                h: 22,
                            },
                            color: theme.fg,
                            font_size: 12,
                            bold: false,
                            flags: DT_LEFT
                                | DT_VCENTER
                                | DT_SINGLELINE
                                | DT_END_ELLIPSIS
                                | DT_NOPREFIX,
                        });
                        b.hits.push((row_rc, BubbleAction::OpenAgent(*orig_idx)));
                    }
                }
            }
        }
        cy += sec1_h + 10;

        // --- Section 2: 会話 ---
        let msg_w = content_w - 44;
        let mut msg_heights: Vec<i32> = Vec::with_capacity(b.messages.len());
        let mut total_msgs_h = 0;
        for m in &b.messages {
            let mh = measure_wrapped_height(&m.text, msg_w - 16, 13, false) + 18;
            msg_heights.push(mh);
            total_msgs_h += mh + 8;
        }
        let sec2_h = if b.conversation_open {
            40 + total_msgs_h + 24 + 62 + 24
        } else {
            36
        };
        let sec2_rc = HitRect {
            x: inner_x,
            y: cy,
            w: content_w,
            h: sec2_h,
        };
        if sec2_rc.y + sec2_rc.h > content_top && sec2_rc.y < content_top + content_h {
            canvas.fill_rounded_rect(
                sec2_rc.x,
                sec2_rc.y,
                sec2_rc.w,
                sec2_rc.h,
                10.0,
                theme.muted_surface,
            );
            canvas.stroke_rounded_rect(
                sec2_rc.x, sec2_rc.y, sec2_rc.w, sec2_rc.h, 10.0, 1.0, theme.line,
            );
            let sum_rc = HitRect {
                x: sec2_rc.x + 10,
                y: sec2_rc.y + 8,
                w: sec2_rc.w - 20,
                h: 22,
            };
            texts.push(TextDraw {
                text: format!("{} 会話", if b.conversation_open { "▼" } else { "▶" }),
                rect: sum_rc,
                color: theme.gold,
                font_size: 13,
                bold: false,
                flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
            });
            b.hits.push((sum_rc, BubbleAction::ToggleConversation));

            if b.conversation_open {
                let mut my = sec2_rc.y + 38;
                for (m, &mh) in b.messages.iter().zip(msg_heights.iter()) {
                    let bx = if m.is_user {
                        sec2_rc.x + 30
                    } else {
                        sec2_rc.x + 10
                    };
                    let bw = sec2_rc.w - if m.is_user { 40 } else { 20 };
                    let bg = if m.is_user {
                        theme.user_bubble
                    } else {
                        theme.surface
                    };
                    canvas.fill_rounded_rect(bx, my, bw, mh, 10.0, bg);
                    let display_text = format_markdown_display(&m.text);
                    texts.push(TextDraw {
                        text: display_text,
                        rect: HitRect {
                            x: bx + 10,
                            y: my + 8,
                            w: bw - 20,
                            h: mh - 14,
                        },
                        color: theme.fg,
                        font_size: 13,
                        bold: false,
                        flags: DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
                    });
                    my += mh + 8;
                }

                // Label + Input box + Send button
                texts.push(TextDraw {
                    text: "船長へのメッセージ".to_owned(),
                    rect: HitRect {
                        x: sec2_rc.x + 10,
                        y: my + 2,
                        w: sec2_rc.w - 20,
                        h: 18,
                    },
                    color: theme.fg,
                    font_size: 12,
                    bold: false,
                    flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
                });
                my += 24;

                let send_w = 64;
                let input_w = (sec2_rc.w - 20 - send_w - 8).max(80);
                let input_h = 54;
                let input_rc = HitRect {
                    x: sec2_rc.x + 10,
                    y: my,
                    w: input_w,
                    h: input_h,
                };
                canvas.fill_rounded_rect(
                    input_rc.x,
                    input_rc.y,
                    input_rc.w,
                    input_rc.h,
                    8.0,
                    theme.input,
                );
                canvas.stroke_rounded_rect(
                    input_rc.x,
                    input_rc.y,
                    input_rc.w,
                    input_rc.h,
                    8.0,
                    1.0,
                    theme.border,
                );
                // Only place native EDIT overlay if it fits cleanly inside the scroll viewport
                if input_rc.y >= content_top && input_rc.y + input_rc.h <= content_top + content_h {
                    b.input_rect_in_win = Some(HitRect {
                        x: input_rc.x + 2,
                        y: input_rc.y + 2,
                        w: input_rc.w - 4,
                        h: input_rc.h - 4,
                    });
                }

                let send_rc = HitRect {
                    x: input_rc.x + input_rc.w + 8,
                    y: my + input_h - 34,
                    w: send_w,
                    h: 34,
                };
                let send_bg = if b.hover == Some(BubbleAction::Send) {
                    theme.gold
                } else {
                    theme.button_bg
                };
                canvas.fill_rounded_rect(send_rc.x, send_rc.y, send_rc.w, send_rc.h, 8.0, send_bg);
                texts.push(TextDraw {
                    text: "送信".to_owned(),
                    rect: send_rc,
                    color: theme.button_fg,
                    font_size: 13,
                    bold: true,
                    flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                });
                b.hits.push((send_rc, BubbleAction::Send));
                my += input_h + 6;

                texts.push(TextDraw {
                    text: b.status_text.clone(),
                    rect: HitRect {
                        x: sec2_rc.x + 10,
                        y: my,
                        w: sec2_rc.w - 20,
                        h: 18,
                    },
                    color: theme.border,
                    font_size: 11,
                    bold: false,
                    flags: DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                });
            }
        }
        cy += sec2_h + 10;

        // --- Section 3: リマインダー (`#reminder-notices`) ---
        let rem_count = live_snap.reminders.len().min(4);
        let sec3_h = if b.reminders_open {
            if rem_count == 0 {
                68
            } else {
                38 + rem_count as i32 * 28 + 8
            }
        } else {
            36
        };
        let sec3_rc = HitRect {
            x: inner_x,
            y: cy,
            w: content_w,
            h: sec3_h,
        };
        if sec3_rc.y + sec3_rc.h > content_top && sec3_rc.y < content_top + content_h {
            canvas.fill_rounded_rect(
                sec3_rc.x,
                sec3_rc.y,
                sec3_rc.w,
                sec3_rc.h,
                10.0,
                theme.muted_surface,
            );
            canvas.stroke_rounded_rect(
                sec3_rc.x, sec3_rc.y, sec3_rc.w, sec3_rc.h, 10.0, 1.0, theme.line,
            );
            let sum_rc = HitRect {
                x: sec3_rc.x + 10,
                y: sec3_rc.y + 8,
                w: sec3_rc.w - 20,
                h: 22,
            };
            texts.push(TextDraw {
                text: format!(
                    "{} リマインダー（{}件）",
                    if b.reminders_open { "▼" } else { "▶" },
                    live_snap.reminders.len()
                ),
                rect: sum_rc,
                color: theme.gold,
                font_size: 13,
                bold: false,
                flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
            });
            b.hits.push((sum_rc, BubbleAction::ToggleReminders));
            if b.reminders_open {
                if rem_count == 0 {
                    texts.push(TextDraw {
                        text: "予定・通知待ちのリマインダーはありません。".to_owned(),
                        rect: HitRect {
                            x: sec3_rc.x + 10,
                            y: sec3_rc.y + 38,
                            w: sec3_rc.w - 20,
                            h: 22,
                        },
                        color: theme.border,
                        font_size: 12,
                        bold: false,
                        flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
                    });
                } else {
                    for (idx, rem) in live_snap.reminders.iter().take(rem_count).enumerate() {
                        let ry = sec3_rc.y + 38 + idx as i32 * 28;
                        texts.push(TextDraw {
                            text: format!(
                                "{} {} - {}",
                                if rem.fired { "🔔" } else { "⏰" },
                                rem.title,
                                rem.message
                            ),
                            rect: HitRect {
                                x: sec3_rc.x + 10,
                                y: ry,
                                w: sec3_rc.w - 76,
                                h: 24,
                            },
                            color: theme.fg,
                            font_size: 12,
                            bold: false,
                            flags: DT_LEFT
                                | DT_VCENTER
                                | DT_SINGLELINE
                                | DT_END_ELLIPSIS
                                | DT_NOPREFIX,
                        });
                        let ack_rc = HitRect {
                            x: sec3_rc.x + sec3_rc.w - 60,
                            y: ry + 2,
                            w: 50,
                            h: 20,
                        };
                        canvas.fill_rounded_rect(
                            ack_rc.x,
                            ack_rc.y,
                            ack_rc.w,
                            ack_rc.h,
                            4.0,
                            theme.button_bg,
                        );
                        texts.push(TextDraw {
                            text: "確認".to_owned(),
                            rect: ack_rc,
                            color: theme.button_fg,
                            font_size: 11,
                            bold: true,
                            flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                        });
                        b.hits.push((ack_rc, BubbleAction::AckReminder(idx)));
                    }
                }
            }
        }
        cy += sec3_h + 10;

        // --- Section 4: 専用セッション (`#session-section`) ---
        const SESSION_KINDS: [&str; 7] = [
            "claude", "codex", "muse", "agy", "copilot", "grok", "cursor",
        ];
        const SESSION_EFFORTS: [&str; 4] = ["auto", "low", "medium", "high"];
        let sec4_h = if b.session_open { 104 } else { 36 };
        let sec4_rc = HitRect {
            x: inner_x,
            y: cy,
            w: content_w,
            h: sec4_h,
        };
        if sec4_rc.y + sec4_rc.h > content_top && sec4_rc.y < content_top + content_h {
            canvas.fill_rounded_rect(
                sec4_rc.x,
                sec4_rc.y,
                sec4_rc.w,
                sec4_rc.h,
                10.0,
                theme.muted_surface,
            );
            canvas.stroke_rounded_rect(
                sec4_rc.x, sec4_rc.y, sec4_rc.w, sec4_rc.h, 10.0, 1.0, theme.line,
            );
            let sum_rc = HitRect {
                x: sec4_rc.x + 10,
                y: sec4_rc.y + 8,
                w: sec4_rc.w - 20,
                h: 22,
            };
            texts.push(TextDraw {
                text: format!(
                    "{} 専用セッション管理",
                    if b.session_open { "▼" } else { "▶" }
                ),
                rect: sum_rc,
                color: theme.gold,
                font_size: 13,
                bold: false,
                flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
            });
            b.hits.push((sum_rc, BubbleAction::ToggleSession));
            if b.session_open {
                let kind_lbl = SESSION_KINDS[b.session_kind_idx % SESSION_KINDS.len()];
                let eff_lbl = SESSION_EFFORTS[b.session_effort_idx % SESSION_EFFORTS.len()];
                let k_rc = HitRect {
                    x: sec4_rc.x + 10,
                    y: sec4_rc.y + 36,
                    w: 120,
                    h: 24,
                };
                canvas.fill_rounded_rect(k_rc.x, k_rc.y, k_rc.w, k_rc.h, 6.0, theme.surface);
                texts.push(TextDraw {
                    text: format!("種別: {kind_lbl} ▸"),
                    rect: k_rc,
                    color: theme.fg,
                    font_size: 11,
                    bold: false,
                    flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                });
                b.hits.push((k_rc, BubbleAction::CycleSessionKind));

                let e_rc = HitRect {
                    x: k_rc.x + 128,
                    y: sec4_rc.y + 36,
                    w: 110,
                    h: 24,
                };
                canvas.fill_rounded_rect(e_rc.x, e_rc.y, e_rc.w, e_rc.h, 6.0, theme.surface);
                texts.push(TextDraw {
                    text: format!("推論: {eff_lbl} ▸"),
                    rect: e_rc,
                    color: theme.fg,
                    font_size: 11,
                    bold: false,
                    flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                });
                b.hits.push((e_rc, BubbleAction::CycleSessionEffort));

                let start_rc = HitRect {
                    x: sec4_rc.x + 10,
                    y: sec4_rc.y + 68,
                    w: 116,
                    h: 26,
                };
                canvas.fill_rounded_rect(
                    start_rc.x,
                    start_rc.y,
                    start_rc.w,
                    start_rc.h,
                    6.0,
                    theme.button_bg,
                );
                texts.push(TextDraw {
                    text: "専用セッション開始".to_owned(),
                    rect: start_rc,
                    color: theme.button_fg,
                    font_size: 11,
                    bold: true,
                    flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                });
                b.hits.push((start_rc, BubbleAction::SessionStart));

                let stop_rc = HitRect {
                    x: start_rc.x + 124,
                    y: sec4_rc.y + 68,
                    w: 84,
                    h: 26,
                };
                canvas.fill_rounded_rect(
                    stop_rc.x,
                    stop_rc.y,
                    stop_rc.w,
                    stop_rc.h,
                    6.0,
                    theme.surface,
                );
                texts.push(TextDraw {
                    text: "船長を停止".to_owned(),
                    rect: stop_rc,
                    color: theme.fg,
                    font_size: 11,
                    bold: false,
                    flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                });
                b.hits.push((stop_rc, BubbleAction::SessionStop));
            }
        }
        cy += sec4_h + 10;

        // --- Section 5: 接続・起動情報 (`#connection-section`) ---
        let sec5_h = if b.connection_open { 86 } else { 36 };
        let sec5_rc = HitRect {
            x: inner_x,
            y: cy,
            w: content_w,
            h: sec5_h,
        };
        if sec5_rc.y + sec5_rc.h > content_top && sec5_rc.y < content_top + content_h {
            canvas.fill_rounded_rect(
                sec5_rc.x,
                sec5_rc.y,
                sec5_rc.w,
                sec5_rc.h,
                10.0,
                theme.muted_surface,
            );
            canvas.stroke_rounded_rect(
                sec5_rc.x, sec5_rc.y, sec5_rc.w, sec5_rc.h, 10.0, 1.0, theme.line,
            );
            let sum_rc = HitRect {
                x: sec5_rc.x + 10,
                y: sec5_rc.y + 8,
                w: sec5_rc.w - 20,
                h: 22,
            };
            texts.push(TextDraw {
                text: format!(
                    "{} 接続・起動情報（{}）",
                    if b.connection_open { "▼" } else { "▶" },
                    if live_snap.connected {
                        "接続済み"
                    } else {
                        "未接続"
                    }
                ),
                rect: sum_rc,
                color: theme.gold,
                font_size: 13,
                bold: false,
                flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
            });
            b.hits.push((sum_rc, BubbleAction::ToggleConnection));
            if b.connection_open {
                let srv = ui.prefs.server_url.as_deref().unwrap_or("未設定");
                texts.push(TextDraw {
                    text: format!("接続先: {srv}"),
                    rect: HitRect {
                        x: sec5_rc.x + 10,
                        y: sec5_rc.y + 36,
                        w: sec5_rc.w - 20,
                        h: 20,
                    },
                    color: theme.fg,
                    font_size: 11,
                    bold: false,
                    flags: DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                });
                texts.push(TextDraw {
                    text: format!(
                        "外観: {} / テーマ: {} / 音声: {}",
                        ui.prefs.appearance,
                        ui.prefs.color_theme,
                        if !ui.prefs.voice_enabled {
                            "オフ"
                        } else if ui.prefs.voice_engine == "voicevox" {
                            ui.prefs
                                .voice_choices
                                .active
                                .map(VoiceSource::label)
                                .unwrap_or("未設定")
                        } else {
                            &ui.prefs.voice_engine
                        }
                    ),
                    rect: HitRect {
                        x: sec5_rc.x + 10,
                        y: sec5_rc.y + 56,
                        w: sec5_rc.w - 20,
                        h: 20,
                    },
                    color: theme.border,
                    font_size: 11,
                    bold: false,
                    flags: DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                });
            }
        }
        cy += sec5_h + 10;

        // Prevent scrolled body text from bleeding onto header or footer
        texts.retain(|t| {
            let in_header = t.rect.y + t.rect.h <= content_top;
            let in_footer = t.rect.y >= footer_y;
            let in_viewport = t.rect.y >= content_top - 2 && t.rect.y + t.rect.h <= footer_y + 2;
            in_header || in_footer || in_viewport
        });
        let _ = content_clip;

        let total_content_h = cy - start_y;
        b.max_scroll = (total_content_h - content_h).max(0);
        b.scroll_y = b.scroll_y.clamp(0, b.max_scroll);

        // Mask any overflow above content_top or below footer_y back to card bg
        canvas.fill_rounded_rect(
            card_x + 3,
            card_y + 3,
            card_w - 6,
            content_top - card_y - 3,
            18.0,
            theme.bg,
        );
        // Re-draw header cleanly on top of mask
        if let Some((tw, th, rgba)) = decode_portrait_thumb(&char_id, 52, 60) {
            let ox = inner_x + (52 - tw as i32) / 2;
            let oy = header_y + (60 - th as i32) / 2;
            canvas.blit_rgba(ox, oy, tw, th, &rgba);
        }
        if b.hover == Some(BubbleAction::ToggleMaximize) {
            canvas.fill_rounded_rect(max_rc.x, max_rc.y, max_rc.w, max_rc.h, 6.0, theme.surface);
        }
        if b.hover == Some(BubbleAction::Close) {
            canvas.fill_rounded_rect(
                close_rc.x,
                close_rc.y,
                close_rc.w,
                close_rc.h,
                6.0,
                theme.close_hover,
            );
        }

        // Mask bottom footer area
        canvas.fill_rounded_rect(
            card_x + 3,
            footer_y - 4,
            card_w - 6,
            (card_y + card_h) - (footer_y - 4) - 3,
            16.0,
            theme.bg,
        );

        // Gold scrollbar track & thumb
        let sb_x = inner_x + inner_w - 7;
        canvas.fill_rounded_rect(sb_x, content_top, 6, content_h, 3.0, theme.input);
        if b.max_scroll > 0 {
            let ratio = content_h as f32 / total_content_h.max(1) as f32;
            let thumb_h = ((content_h as f32 * ratio).round() as i32).clamp(28, content_h);
            let thumb_y = content_top
                + ((content_h - thumb_h) as f32 * (b.scroll_y as f32 / b.max_scroll as f32)).round()
                    as i32;
            canvas.fill_rounded_rect(sb_x, thumb_y, 6, thumb_h, 3.0, theme.button_bg);
            b.scrollbar_track = Some((
                HitRect {
                    x: sb_x - 4,
                    y: content_top,
                    w: 14,
                    h: content_h,
                },
                thumb_h,
            ));
        } else {
            b.scrollbar_track = None;
        }

        // Footer buttons: 操舵室を開く / ツール / 設定
        let btns = [
            ("操舵室を開く", BubbleAction::OpenBrowser, 110),
            ("ツール", BubbleAction::OpenTools, 72),
            ("設定", BubbleAction::OpenSettings, 64),
        ];
        let mut bx = inner_x;
        for (label, act, bw) in btns {
            let rc = HitRect {
                x: bx,
                y: footer_y + 4,
                w: bw,
                h: 32,
            };
            let bg = if b.hover == Some(act) {
                theme.gold
            } else {
                theme.button_bg
            };
            canvas.fill_rounded_rect(rc.x, rc.y, rc.w, rc.h, 8.0, bg);
            texts.push(TextDraw {
                text: label.to_owned(),
                rect: rc,
                color: theme.button_fg,
                font_size: 13,
                bold: true,
                flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            });
            b.hits.push((rc, act));
            bx += bw + 8;
        }

        // Re-stroke outer gold border crisply
        canvas.stroke_rounded_rect(card_x, card_y, card_w, card_h, 20.0, 2.0, theme.gold);
        if !b.maximized {
            let tail_cx = (w - 47) as f32;
            let card_bottom = (card_y + card_h) as f32;
            canvas.draw_speech_tail(tail_cx, card_bottom, 12.5, 2.0, theme.bg, theme.gold);
        }

        unsafe { present_layered(b.hwnd, &canvas, &texts, None) };
        Some((b.hwnd, b.edit_host, b.edit_ctrl, b.input_rect_in_win))
    });
    if let Some((hwnd, edit_host, edit_ctrl, input_rect)) = overlay {
        sync_edit_overlay_position_raw(hwnd, edit_host, edit_ctrl, input_rect);
    }
}

fn handle_bubble_send() {
    let text = UI.with(|cell| {
        let guard = cell.borrow();
        let b = guard.as_ref()?.bubble.as_ref()?;
        let len = unsafe { GetWindowTextLengthW(b.edit_ctrl) };
        if len <= 0 {
            return None;
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let got = unsafe { GetWindowTextW(b.edit_ctrl, buf.as_mut_ptr(), buf.len() as i32) };
        if got <= 0 {
            return None;
        }
        let s = String::from_utf16_lossy(&buf[..got as usize])
            .trim()
            .to_owned();
        if s.is_empty() {
            return None;
        }
        let empty = wide("");
        unsafe { SetWindowTextW(b.edit_ctrl, empty.as_ptr()) };
        Some(s)
    });
    let Some(msg) = text else {
        return;
    };
    let speak_prefs = UI.with(|cell| {
        let mut guard = cell.borrow_mut();
        let ui = guard.as_mut()?;
        if let Some(b) = ui.bubble.as_mut() {
            b.messages.push(ChatMessage {
                is_user: true,
                text: msg.clone(),
            });
            b.status_text = "メッセージを受け付けました。".to_owned();
            b.scroll_y = b.max_scroll.saturating_add(120);
        }
        Some(ui.prefs.clone())
    });
    if let Some(prefs) = speak_prefs {
        let server_url = prefs.server_url.clone();
        let msg_for_srv = msg.clone();
        if let (Some(url), Ok(session)) = (server_url, std::env::var("SODA_SESSION")) {
            let voice_prefs = prefs.clone();
            let portrait_raw = UI.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .map(|ui| ui.portrait_hwnd as usize)
                    .unwrap_or(0)
            });
            std::thread::spawn(move || {
                let reply = http_post_loopback_json(
                    &url,
                    &session,
                    "/api/v1/assistant/chat",
                    &serde_json::json!({ "text": msg_for_srv }),
                )
                .and_then(|v| v.get("reply").and_then(Value::as_str).map(str::to_owned));
                if let Some(text) = reply {
                    if let Ok(mut pending) = PENDING_CHAT_REPLIES.lock() {
                        pending.push(text.clone());
                    }
                    if portrait_raw != 0 {
                        unsafe {
                            PostMessageW(portrait_raw as HWND, WM_LIVE_SYNC, 0, 0);
                        }
                    }
                    if voice_prefs.voice_enabled {
                        speak_text_async(text, voice_prefs);
                    }
                } else if voice_prefs.voice_enabled {
                    speak_text_async(format!("承知しました。{msg_for_srv}"), voice_prefs);
                }
            });
        } else if prefs.voice_enabled {
            speak_text_async(format!("承知しました。{msg}"), prefs);
        }
    }
    redraw_bubble();
    redraw_tools();
}

unsafe extern "system" fn edit_host_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CTLCOLOREDIT {
        let hdc = wparam as HDC;
        let (fg, bg, brush) = UI.with(|cell| {
            if let Ok(guard) = cell.try_borrow() {
                let theme = guard
                    .as_ref()
                    .map(|ui| Theme::for_mode(&ui.prefs.appearance))
                    .unwrap_or_else(Theme::dark);
                let brush = guard
                    .as_ref()
                    .and_then(|ui| ui.bubble.as_ref())
                    .map(|b| b.edit_bg_brush)
                    .unwrap_or(null_mut());
                (theme.fg, theme.input, brush)
            } else {
                let theme = Theme::dark();
                (theme.fg, theme.input, null_mut())
            }
        });
        unsafe {
            SetTextColor(hdc, colorref(fg));
            SetBkColor(hdc, colorref(bg));
        }
        if !brush.is_null() {
            return brush as LRESULT;
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn bubble_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            let scale = dpi_scale(hwnd);
            let x = px_to_dip((lparam & 0xFFFF) as i16 as i32, scale);
            let y = px_to_dip(((lparam >> 16) & 0xFFFF) as i16 as i32, scale);
            let started_scroll = UI.with(|cell| {
                let mut guard = cell.borrow_mut();
                let Some(b) = guard.as_mut().and_then(|ui| ui.bubble.as_mut()) else {
                    return false;
                };
                if b.max_scroll > 0
                    && let Some((track, thumb_h)) = b.scrollbar_track
                    && track.contains(x, y)
                {
                    b.scrollbar_dragging = true;
                    b.scroll_y = scroll_y_from_pointer(y, track, thumb_h, b.max_scroll);
                    return true;
                }
                false
            });
            if started_scroll {
                unsafe { SetCapture(hwnd) };
                redraw_bubble();
                return 0;
            }
            let edge = UI.with(|cell| {
                let guard = cell.borrow();
                let b = guard.as_ref()?.bubble.as_ref()?;
                if b.maximized {
                    return None;
                }
                hit_bubble_resize(x, y, b.width, b.height)
            });
            if let Some(edge) = edge {
                let mut cursor: POINT = unsafe { zeroed() };
                let mut wr: RECT = unsafe { zeroed() };
                unsafe {
                    GetCursorPos(&mut cursor);
                    GetWindowRect(hwnd, &mut wr);
                    SetCapture(hwnd);
                }
                UI.with(|cell| {
                    if let Some(b) = cell.borrow_mut().as_mut().and_then(|ui| ui.bubble.as_mut()) {
                        b.resizing = Some(edge);
                        b.resize_start_cursor = cursor;
                        b.resize_start_rect = wr;
                    }
                });
            }
            0
        }
        WM_MOUSEMOVE => {
            let scale = dpi_scale(hwnd);
            let y_dip = px_to_dip(((lparam >> 16) & 0xFFFF) as i16 as i32, scale);
            let scrolled = UI.with(|cell| {
                let mut guard = cell.borrow_mut();
                let Some(b) = guard.as_mut().and_then(|ui| ui.bubble.as_mut()) else {
                    return false;
                };
                if b.scrollbar_dragging
                    && let Some((track, thumb_h)) = b.scrollbar_track
                {
                    b.scroll_y = scroll_y_from_pointer(y_dip, track, thumb_h, b.max_scroll);
                    return true;
                }
                false
            });
            if scrolled {
                redraw_bubble();
                return 0;
            }
            let resized = UI.with(|cell| {
                let mut guard = cell.borrow_mut();
                let b = guard.as_mut()?.bubble.as_mut()?;
                let edge = b.resizing?;
                let mut cursor: POINT = unsafe { zeroed() };
                unsafe { GetCursorPos(&mut cursor) };
                let next = compute_resized_rect(
                    b.resize_start_rect,
                    edge,
                    cursor.x - b.resize_start_cursor.x,
                    cursor.y - b.resize_start_cursor.y,
                    dip_to_px(320, scale),
                    dip_to_px(420, scale),
                );
                let nw = next.right - next.left;
                let nh = next.bottom - next.top;
                let lw = px_to_dip(nw, scale).max(200);
                let lh = px_to_dip(nh, scale).max(200);
                b.width = lw;
                b.height = lh;
                b.normal_width = lw;
                b.normal_height = lh;
                Some((next.left, next.top, nw, nh))
            });
            if let Some((nx, ny, nw, nh)) = resized {
                unsafe {
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        nx,
                        ny,
                        nw,
                        nh,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                redraw_bubble();
                return 0;
            }
            let x = px_to_dip((lparam & 0xFFFF) as i16 as i32, scale);
            let y = px_to_dip(((lparam >> 16) & 0xFFFF) as i16 as i32, scale);
            let (changed, over_btn, edge) = UI.with(|cell| {
                let mut guard = cell.borrow_mut();
                let Some(b) = guard.as_mut().and_then(|ui| ui.bubble.as_mut()) else {
                    return (false, false, None);
                };
                let edge = if b.maximized {
                    None
                } else {
                    hit_bubble_resize(x, y, b.width, b.height)
                };
                let next = if edge.is_some() {
                    None
                } else {
                    b.hits
                        .iter()
                        .rev()
                        .find(|(rc, _)| rc.contains(x, y))
                        .map(|(_, a)| *a)
                };
                let changed = next != b.hover;
                b.hover = next;
                (changed, next.is_some(), edge)
            });
            unsafe {
                let cur = if let Some(e) = edge {
                    cursor_for_resize(e)
                } else if over_btn {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                SetCursor(LoadCursorW(null_mut(), cur));
            }
            if changed {
                redraw_bubble();
            }
            0
        }
        WM_LBUTTONUP => {
            let was_resizing = UI.with(|cell| {
                let mut guard = cell.borrow_mut();
                if let Some(b) = guard.as_mut().and_then(|ui| ui.bubble.as_mut()) {
                    let sb = b.scrollbar_dragging;
                    b.scrollbar_dragging = false;
                    sb || b.resizing.take().is_some()
                } else {
                    false
                }
            });
            if was_resizing {
                unsafe { ReleaseCapture() };
                return 0;
            }
            let scale = dpi_scale(hwnd);
            let x = px_to_dip((lparam & 0xFFFF) as i16 as i32, scale);
            let y = px_to_dip(((lparam >> 16) & 0xFFFF) as i16 as i32, scale);
            let action = UI.with(|cell| {
                let guard = cell.borrow();
                let b = guard.as_ref()?.bubble.as_ref()?;
                b.hits
                    .iter()
                    .rev()
                    .find(|(rc, _)| rc.contains(x, y))
                    .map(|(_, a)| *a)
            });
            if let Some(act) = action {
                match act {
                    BubbleAction::Close => hide_bubble_window(),
                    BubbleAction::StopVoice => {
                        stop_voice_playback();
                        redraw_bubble();
                    }
                    BubbleAction::FocusNotices => {
                        UI.with(|cell| {
                            if let Some(b) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.bubble.as_mut())
                            {
                                b.notices_open = true;
                                b.scroll_y = 0;
                            }
                        });
                        redraw_bubble();
                    }
                    BubbleAction::ToggleNotices => {
                        UI.with(|cell| {
                            if let Some(b) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.bubble.as_mut())
                            {
                                b.notices_open = !b.notices_open;
                            }
                        });
                        redraw_bubble();
                    }
                    BubbleAction::NoticeSendKey(idx, key_id) => {
                        let pane_id = LIVE_SNAPSHOT
                            .lock()
                            .ok()
                            .and_then(|g| g.as_ref().and_then(|s| s.notices.get(idx).map(|n| n.pane_id.clone())))
                            .unwrap_or_default();
                        let url = UI.with(|cell| cell.borrow().as_ref().and_then(|ui| ui.prefs.server_url.clone()));
                        if !pane_id.is_empty()
                            && let Some(url) = url
                            && let Ok(session) = std::env::var("SODA_SESSION")
                        {
                            let data = match key_id {
                                0 => "\r",
                                1 => "\x1b",
                                2 => "y\r",
                                _ => "n\r",
                            };
                            let path = format!("/api/v1/panes/{pane_id}/input-raw");
                            std::thread::spawn(move || {
                                let _ = http_post_loopback_json(
                                    &url,
                                    &session,
                                    &path,
                                    &serde_json::json!({ "data": data }),
                                );
                            });
                        }
                    }
                    BubbleAction::NoticeOpen(_idx) => {
                        let url = UI.with(|cell| cell.borrow().as_ref().and_then(|ui| ui.prefs.server_url.clone()));
                        if let Some(url) = url {
                            open_sodashitsu_webview_or_browser(&url);
                        }
                    }
                    BubbleAction::ToggleMaximize => {
                        UI.with(|cell| {
                            if let Some(b) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.bubble.as_mut())
                            {
                                b.maximized = !b.maximized;
                            }
                        });
                        reposition_bubble_above_portrait();
                        redraw_bubble();
                    }
                    BubbleAction::ToggleAgents => {
                        UI.with(|cell| {
                            if let Some(b) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.bubble.as_mut())
                            {
                                b.agents_open = !b.agents_open;
                            }
                        });
                        redraw_bubble();
                    }
                    BubbleAction::AgentFilter(f) => {
                        UI.with(|cell| {
                            if let Some(b) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.bubble.as_mut())
                            {
                                b.agent_filter = f;
                            }
                        });
                        redraw_bubble();
                    }
                    BubbleAction::OpenAgent(idx) => {
                        let url = UI.with(|cell| {
                            cell.borrow()
                                .as_ref()
                                .and_then(|ui| ui.prefs.server_url.clone())
                        });
                        let agent = LIVE_SNAPSHOT.lock().ok().and_then(|g| {
                            g.as_ref().and_then(|s| s.agents.get(idx).cloned())
                        });
                        if let (Some(url), Some(agent), Ok(session)) =
                            (url.clone(), agent, std::env::var("SODA_SESSION"))
                            && let (Ok(ws_id), Ok(pane_id)) = (
                                uuid::Uuid::parse_str(&agent.workspace_id),
                                uuid::Uuid::parse_str(&agent.pane_id),
                            )
                        {
                            crate::windows_terminal_ui::open_terminal_window(
                                url,
                                session,
                                ws_id,
                                pane_id,
                                None,
                                agent.label,
                            );
                        } else if let Some(url) = url {
                            open_url_in_browser(&url);
                        }
                    }
                    BubbleAction::ToggleReminders => {
                        UI.with(|cell| {
                            if let Some(b) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.bubble.as_mut())
                            {
                                b.reminders_open = !b.reminders_open;
                            }
                        });
                        redraw_bubble();
                    }
                    BubbleAction::AckReminder(idx) => {
                        let rem_id = LIVE_SNAPSHOT
                            .lock()
                            .ok()
                            .and_then(|g| g.as_ref().and_then(|s| s.reminders.get(idx).map(|r| r.id.clone())))
                            .unwrap_or_default();
                        let url = UI.with(|cell| cell.borrow().as_ref().and_then(|ui| ui.prefs.server_url.clone()));
                        if !rem_id.is_empty()
                            && let Some(url) = url
                            && let Ok(session) = std::env::var("SODA_SESSION")
                        {
                            std::thread::spawn(move || {
                                let _ = http_post_loopback_json(
                                    &url,
                                    &session,
                                    "/api/v1/assistant/reminders/ack",
                                    &serde_json::json!({ "id": rem_id }),
                                );
                                trigger_live_sync_async();
                            });
                        }
                    }
                    BubbleAction::ToggleConversation => {
                        UI.with(|cell| {
                            if let Some(b) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.bubble.as_mut())
                            {
                                b.conversation_open = !b.conversation_open;
                            }
                        });
                        redraw_bubble();
                    }
                    BubbleAction::Send => handle_bubble_send(),
                    BubbleAction::ToggleSession => {
                        UI.with(|cell| {
                            if let Some(b) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.bubble.as_mut())
                            {
                                b.session_open = !b.session_open;
                            }
                        });
                        redraw_bubble();
                    }
                    BubbleAction::CycleSessionKind => {
                        UI.with(|cell| {
                            if let Some(b) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.bubble.as_mut())
                            {
                                b.session_kind_idx = (b.session_kind_idx + 1) % 7;
                            }
                        });
                        redraw_bubble();
                    }
                    BubbleAction::CycleSessionEffort => {
                        UI.with(|cell| {
                            if let Some(b) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.bubble.as_mut())
                            {
                                b.session_effort_idx = (b.session_effort_idx + 1) % 4;
                            }
                        });
                        redraw_bubble();
                    }
                    BubbleAction::SessionStart => {
                        const KINDS: [&str; 7] = ["claude", "codex", "muse", "agy", "copilot", "grok", "cursor"];
                        const EFFORTS: [&str; 4] = ["auto", "low", "medium", "high"];
                        let (kind, effort, url) = UI.with(|cell| {
                            let guard = cell.borrow();
                            let ui = guard.as_ref();
                            let (ki, ei) = ui
                                .and_then(|u| u.bubble.as_ref())
                                .map(|b| (b.session_kind_idx, b.session_effort_idx))
                                .unwrap_or((0, 0));
                            (
                                KINDS[ki % KINDS.len()].to_owned(),
                                EFFORTS[ei % EFFORTS.len()].to_owned(),
                                ui.and_then(|u| u.prefs.server_url.clone()),
                            )
                        });
                        if let Some(url) = url
                            && let Ok(session) = std::env::var("SODA_SESSION")
                        {
                            std::thread::spawn(move || {
                                let _ = http_post_loopback_json(
                                    &url,
                                    &session,
                                    "/api/v1/assistant/ensure",
                                    &serde_json::json!({ "engine": kind, "kind": kind, "effort": effort }),
                                );
                                trigger_live_sync_async();
                            });
                        }
                    }
                    BubbleAction::SessionStop => {
                        let url = UI.with(|cell| cell.borrow().as_ref().and_then(|ui| ui.prefs.server_url.clone()));
                        if let Some(url) = url
                            && let Ok(session) = std::env::var("SODA_SESSION")
                        {
                            std::thread::spawn(move || {
                                let _ = http_post_loopback_json(
                                    &url,
                                    &session,
                                    "/api/v1/assistant/stop",
                                    &serde_json::json!({}),
                                );
                                trigger_live_sync_async();
                            });
                        }
                    }
                    BubbleAction::ToggleConnection => {
                        UI.with(|cell| {
                            if let Some(b) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.bubble.as_mut())
                            {
                                b.connection_open = !b.connection_open;
                            }
                        });
                        redraw_bubble();
                    }
                    BubbleAction::OpenSettings => open_settings_window(),
                    BubbleAction::OpenTools => open_tools_window(),
                    BubbleAction::OpenBrowser => {
                        let url = UI.with(|cell| {
                            cell.borrow()
                                .as_ref()
                                .and_then(|ui| ui.prefs.server_url.clone())
                        });
                        if let Some(url) = url {
                            open_sodashitsu_webview_or_browser(&url);
                        }
                    }
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as i32;
            UI.with(|cell| {
                if let Some(b) = cell.borrow_mut().as_mut().and_then(|ui| ui.bubble.as_mut()) {
                    b.scroll_y = (b.scroll_y - delta / 3).clamp(0, b.max_scroll);
                }
            });
            redraw_bubble();
            0
        }
        WM_CAPTURECHANGED => {
            UI.with(|cell| {
                if let Some(b) = cell.borrow_mut().as_mut().and_then(|ui| ui.bubble.as_mut()) {
                    b.resizing = None;
                }
            });
            0
        }
        WM_CLOSE => {
            hide_bubble_window();
            0
        }
        0x0100 /* WM_KEYDOWN */ if wparam == 0x1B /* VK_ESCAPE */ => {
            hide_bubble_window();
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Hand off draft text from Tools (transcription/OCR/summary/translation) into Bubble's input box.
pub fn send_draft_to_bubble(text: &str) {
    open_bubble_window();
    let edit_ctrl = UI.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|ui| ui.bubble.as_ref())
            .map(|b| b.edit_ctrl)
    });
    if let Some(ctrl) = edit_ctrl {
        let w = wide(text);
        unsafe {
            SetWindowTextW(ctrl, w.as_ptr());
            SetFocus(ctrl);
        }
    }
}

// ============================================================================
// Settings Window (Frameless Transparent Gold-Bordered Card)
// ============================================================================

pub fn open_settings_window() {
    let existing = UI.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|ui| ui.settings.as_ref())
            .map(|s| s.hwnd)
    });
    if let Some(hwnd) = existing
        && unsafe { IsWindow(hwnd) != 0 }
    {
        UI.with(|cell| {
            if let Some(ui) = cell.borrow_mut().as_mut() {
                let current = ui.prefs.clone();
                if let Some(s) = ui.settings.as_mut() {
                    s.draft = current;
                }
            }
        });
        redraw_settings();
        unsafe {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
        return;
    }

    let portrait_hwnd = UI.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|g| g.as_ref().map(|ui| ui.portrait_hwnd))
            .unwrap_or(null_mut())
    });
    let scale = dpi_scale(portrait_hwnd);
    let area = work_area_rect_for(portrait_hwnd);
    let pw = dip_to_px(520, scale).min(area.right - area.left);
    let ph = dip_to_px(660, scale).min(area.bottom - area.top);
    let x = area.left + ((area.right - area.left) - pw) / 2;
    let y = area.top + ((area.bottom - area.top) - ph) / 2;
    let hinstance = unsafe { GetModuleHandleW(null()) };
    let class_w = wide(CLASS_SETTINGS);
    let mut wc: WNDCLASSW = unsafe { zeroed() };
    wc.lpfnWndProc = Some(settings_wnd_proc);
    wc.hInstance = hinstance;
    wc.hCursor = unsafe { LoadCursorW(null_mut(), IDC_ARROW) };
    wc.lpszClassName = class_w.as_ptr();
    unsafe { RegisterClassW(&wc) };

    let title_w = wide("操舵室アシスタント設定");
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            class_w.as_ptr(),
            title_w.as_ptr(),
            WS_POPUP,
            x,
            y,
            pw,
            ph,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        )
    };
    if hwnd.is_null() {
        return;
    }
    apply_sodashitsu_window_icon(hwnd);
    let w = px_to_dip(pw, dpi_scale(hwnd)).max(320);
    let h = px_to_dip(ph, dpi_scale(hwnd)).max(320);
    UI.with(|cell| {
        if let Some(ui) = cell.borrow_mut().as_mut() {
            invalidate_speaker_request();
            ui.settings = Some(SettingsState {
                hwnd,
                width: w,
                height: h,
                scroll_y: 0,
                max_scroll: 0,
                scrollbar_track: None,
                scrollbar_dragging: false,
                draft: ui.prefs.clone(),
                custom_chars: list_custom_characters(),
                voicevox_speakers: Vec::new(),
                status_text: String::new(),
                hits: Vec::new(),
                hover: None,
                dragging: false,
                drag_start_cursor: POINT { x: 0, y: 0 },
                drag_start_win: POINT { x: 0, y: 0 },
                resizing: None,
                resize_start_rect: RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
            });
        }
    });
    redraw_settings();
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
    }
}

fn redraw_settings() {
    UI.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(ui) = guard.as_mut() else {
            return;
        };
        let Some(s) = ui.settings.as_mut() else {
            return;
        };
        let theme = Theme::for_prefs(&s.draft);
        let w = s.width;
        let h = s.height;
        let mut canvas = Canvas::new(w, h);
        let mut texts: Vec<TextDraw> = Vec::new();
        s.hits.clear();

        canvas.fill_rounded_rect(6, 7, w - 8, h - 8, 20.0, [0x00, 0x00, 0x00, 0x66]);
        canvas.fill_rounded_rect(4, 4, w - 8, h - 8, 20.0, theme.bg);
        canvas.stroke_rounded_rect(4, 4, w - 8, h - 8, 20.0, 2.0, theme.gold);

        // Header with icon + 3 window controls (−, □, ✕)
        let icon_rgba = render_sodashitsu_icon_rgba(22, 0.0);
        canvas.blit_rgba(18, 17, 22, 22, &icon_rgba);
        texts.push(TextDraw {
            text: "操舵室アシスタント設定".to_owned(),
            rect: HitRect {
                x: 46,
                y: 16,
                w: w - 160,
                h: 26,
            },
            color: theme.fg,
            font_size: 16,
            bold: true,
            flags: DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        });
        let close_rc = HitRect {
            x: w - 44,
            y: 14,
            w: 28,
            h: 26,
        };
        let max_rc = HitRect {
            x: close_rc.x - 32,
            y: 14,
            w: 28,
            h: 26,
        };
        let min_rc = HitRect {
            x: max_rc.x - 32,
            y: 14,
            w: 28,
            h: 26,
        };
        if s.hover == Some(SettingsAction::Minimize) {
            canvas.fill_rounded_rect(min_rc.x, min_rc.y, min_rc.w, min_rc.h, 6.0, theme.surface);
        }
        if s.hover == Some(SettingsAction::ToggleMaximize) {
            canvas.fill_rounded_rect(max_rc.x, max_rc.y, max_rc.w, max_rc.h, 6.0, theme.surface);
        }
        if s.hover == Some(SettingsAction::Close) {
            canvas.fill_rounded_rect(
                close_rc.x,
                close_rc.y,
                close_rc.w,
                close_rc.h,
                6.0,
                theme.close_hover,
            );
        }
        texts.push(TextDraw {
            text: "−".to_owned(),
            rect: min_rc,
            color: theme.fg,
            font_size: 15,
            bold: false,
            flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        });
        texts.push(TextDraw {
            text: "□".to_owned(),
            rect: max_rc,
            color: theme.fg,
            font_size: 14,
            bold: false,
            flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        });
        texts.push(TextDraw {
            text: "✕".to_owned(),
            rect: close_rc,
            color: theme.fg,
            font_size: 14,
            bold: false,
            flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        });
        s.hits.push((min_rc, SettingsAction::Minimize));
        s.hits.push((max_rc, SettingsAction::ToggleMaximize));
        s.hits.push((close_rc, SettingsAction::Close));

        let inner_x = 20;
        let inner_w = w - 48; // leave 8px for scrollbar
        let content_top = 56;
        let footer_y = h - 58;
        let content_h = (footer_y - 10 - content_top).max(120);
        let mut cy = content_top - s.scroll_y;
        let start_y = cy;

        let draw_pill = |canvas: &mut Canvas,
                         texts: &mut Vec<TextDraw>,
                         hits: &mut Vec<(HitRect, SettingsAction)>,
                         rc: HitRect,
                         label: &str,
                         act: SettingsAction,
                         selected: bool| {
            let bg = if selected {
                theme.button_bg
            } else if s.hover == Some(act) {
                theme.strong_surface
            } else {
                theme.input
            };
            let fg = if selected { theme.button_fg } else { theme.fg };
            canvas.fill_rounded_rect(rc.x, rc.y, rc.w, rc.h, 8.0, bg);
            if !selected {
                canvas.stroke_rounded_rect(rc.x, rc.y, rc.w, rc.h, 8.0, 1.0, theme.border);
            }
            texts.push(TextDraw {
                text: label.to_owned(),
                rect: rc,
                color: fg,
                font_size: 12,
                bold: selected,
                flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            });
            if rc.y + rc.h > content_top && rc.y < footer_y - 8 {
                hits.push((rc, act));
            }
        };

        // Helper for standard 1-row option card
        let draw_section = |canvas: &mut Canvas,
                            texts: &mut Vec<TextDraw>,
                            hits: &mut Vec<(HitRect, SettingsAction)>,
                            title: &str,
                            opts: &[(&str, SettingsAction, bool)],
                            sec_y: i32|
         -> i32 {
            let sec_h = 80;
            if sec_y + sec_h > content_top && sec_y < footer_y - 8 {
                canvas.fill_rounded_rect(inner_x, sec_y, inner_w, sec_h, 10.0, theme.muted_surface);
                canvas.stroke_rounded_rect(inner_x, sec_y, inner_w, sec_h, 10.0, 1.0, theme.line);
                texts.push(TextDraw {
                    text: title.to_owned(),
                    rect: HitRect {
                        x: inner_x + 12,
                        y: sec_y + 10,
                        w: inner_w - 24,
                        h: 20,
                    },
                    color: theme.gold,
                    font_size: 13,
                    bold: true,
                    flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
                });
                let gap = 8;
                let bw = (inner_w - 24 - gap * (opts.len() as i32 - 1)) / opts.len() as i32;
                for (idx, &(label, act, selected)) in opts.iter().enumerate() {
                    let rc = HitRect {
                        x: inner_x + 12 + idx as i32 * (bw + gap),
                        y: sec_y + 36,
                        w: bw,
                        h: 32,
                    };
                    draw_pill(canvas, texts, hits, rc, label, act, selected);
                }
            }
            sec_y + sec_h + 12
        };

        cy = draw_section(
            &mut canvas,
            &mut texts,
            &mut s.hits,
            "基本設定・表示モード",
            &[
                (
                    if s.draft.enabled {
                        "有効: ON"
                    } else {
                        "有効: OFF"
                    },
                    SettingsAction::ToggleEnabled,
                    s.draft.enabled,
                ),
                (
                    "立ち絵表示",
                    SettingsAction::ModeCharacter,
                    s.draft.mode != "tray",
                ),
                (
                    "トレイのみ",
                    SettingsAction::ModeTray,
                    s.draft.mode == "tray",
                ),
            ],
            cy,
        );

        cy = draw_section(
            &mut canvas,
            &mut texts,
            &mut s.hits,
            "外観モード",
            &[
                (
                    "ダーク",
                    SettingsAction::ThemeDark,
                    s.draft.appearance == "dark",
                ),
                (
                    "ライト",
                    SettingsAction::ThemeLight,
                    s.draft.appearance == "light",
                ),
                (
                    "システム",
                    SettingsAction::ThemeSystem,
                    s.draft.appearance == "system",
                ),
                (
                    "操舵室同期",
                    SettingsAction::ThemeSoda,
                    s.draft.appearance == "sodashitsu",
                ),
            ],
            cy,
        );

        // 19-theme color selector card
        let ct_h = 78;
        if cy + ct_h > content_top && cy < footer_y - 8 {
            canvas.fill_rounded_rect(inner_x, cy, inner_w, ct_h, 10.0, theme.muted_surface);
            canvas.stroke_rounded_rect(inner_x, cy, inner_w, ct_h, 10.0, 1.0, theme.line);
            texts.push(TextDraw {
                text: "カラーテーマ（19種）".to_owned(),
                rect: HitRect {
                    x: inner_x + 12,
                    y: cy + 10,
                    w: inner_w - 24,
                    h: 20,
                },
                color: theme.gold,
                font_size: 13,
                bold: true,
                flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
            });
            let cur_lbl = COLOR_THEMES
                .iter()
                .find(|(id, _)| *id == s.draft.color_theme)
                .map(|(_, l)| *l)
                .unwrap_or("標準 (外観連動)");
            draw_pill(
                &mut canvas,
                &mut texts,
                &mut s.hits,
                HitRect {
                    x: inner_x + 12,
                    y: cy + 36,
                    w: 42,
                    h: 30,
                },
                "◀",
                SettingsAction::ColorThemePrev,
                false,
            );
            texts.push(TextDraw {
                text: cur_lbl.to_owned(),
                rect: HitRect {
                    x: inner_x + 62,
                    y: cy + 36,
                    w: inner_w - 124,
                    h: 30,
                },
                color: theme.fg,
                font_size: 13,
                bold: true,
                flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            });
            draw_pill(
                &mut canvas,
                &mut texts,
                &mut s.hits,
                HitRect {
                    x: inner_x + inner_w - 54,
                    y: cy + 36,
                    w: 42,
                    h: 30,
                },
                "▶",
                SettingsAction::ColorThemeNext,
                false,
            );
        }
        cy += ct_h + 12;

        // Character Preview + Persona Card (matching TS `#selected-character-preview`)
        let prev_h = 98;
        if cy + prev_h > content_top && cy < footer_y - 8 {
            canvas.fill_rounded_rect(inner_x, cy, inner_w, prev_h, 10.0, theme.muted_surface);
            canvas.stroke_rounded_rect(inner_x, cy, inner_w, prev_h, 10.0, 1.0, theme.line);
            if let Some((tw, th, rgba)) = decode_portrait_thumb(&s.draft.character_id, 64, 80) {
                canvas.blit_rgba(
                    inner_x + 12 + (64 - tw as i32) / 2,
                    cy + 9 + (80 - th as i32) / 2,
                    tw,
                    th,
                    &rgba,
                );
            }
            let (credit, persona) = match s.draft.character_id.as_str() {
                "captain-female" => (
                    "内蔵キャラクター（操舵室標準）",
                    "明るく落ち着いた案内役。作業の進捗と確認待ちをわかりやすく伝えます。",
                ),
                "captain-male" => (
                    "内蔵キャラクター（操舵室標準）",
                    "簡潔で頼れる船長役。重要な判断事項を要領よく報告します。",
                ),
                "captain-robot" => (
                    "内蔵キャラクター（操舵室標準）",
                    "論理的なサポートロボ。状態変化や異常を的確に通知します。",
                ),
                "sodashitsu-icon" => (
                    "内蔵シンボル（操舵室ロゴ）",
                    "シンプルなアイコン表示モード。アイコン回転の ON/OFF が可能です。",
                ),
                _ => (
                    "カスタムキャラクター素材",
                    "外部から取り込んだ立ち絵素材を使用中です。",
                ),
            };
            texts.push(TextDraw {
                text: format!("選択中: {}", captain_name(&s.draft.character_id)),
                rect: HitRect {
                    x: inner_x + 86,
                    y: cy + 12,
                    w: inner_w - 98,
                    h: 22,
                },
                color: theme.gold,
                font_size: 13,
                bold: true,
                flags: DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            });
            texts.push(TextDraw {
                text: credit.to_owned(),
                rect: HitRect {
                    x: inner_x + 86,
                    y: cy + 36,
                    w: inner_w - 98,
                    h: 18,
                },
                color: theme.border,
                font_size: 11,
                bold: false,
                flags: DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            });
            texts.push(TextDraw {
                text: persona.to_owned(),
                rect: HitRect {
                    x: inner_x + 86,
                    y: cy + 56,
                    w: inner_w - 98,
                    h: 36,
                },
                color: theme.fg,
                font_size: 11,
                bold: false,
                flags: DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX,
            });
        }
        cy += prev_h + 12;

        // --- Character + External Portrait Import Section ---
        let char_sec_h = 166;
        if cy + char_sec_h > content_top && cy < footer_y - 8 {
            canvas.fill_rounded_rect(inner_x, cy, inner_w, char_sec_h, 10.0, theme.muted_surface);
            canvas.stroke_rounded_rect(inner_x, cy, inner_w, char_sec_h, 10.0, 1.0, theme.line);
            texts.push(TextDraw {
                text: format!(
                    "キャラクター・外部立ち絵（追加済み {}件）",
                    s.custom_chars.len()
                ),
                rect: HitRect {
                    x: inner_x + 12,
                    y: cy + 10,
                    w: inner_w - 24,
                    h: 20,
                },
                color: theme.gold,
                font_size: 13,
                bold: true,
                flags: DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            });
            let builtins = [
                (
                    "女性船長",
                    SettingsAction::CharFemale,
                    s.draft.character_id == "captain-female" || s.draft.character_id == "default",
                ),
                (
                    "男性船長",
                    SettingsAction::CharMale,
                    s.draft.character_id == "captain-male",
                ),
                (
                    "ロボット船長",
                    SettingsAction::CharRobot,
                    s.draft.character_id == "captain-robot",
                ),
                (
                    "操舵室",
                    SettingsAction::CharSodaIcon,
                    s.draft.character_id == "sodashitsu-icon",
                ),
            ];
            let gap = 6;
            let bw = (inner_w - 24 - gap * 3) / 4;
            for (i, (label, act, sel)) in builtins.into_iter().enumerate() {
                let rc = HitRect {
                    x: inner_x + 12 + i as i32 * (bw + gap),
                    y: cy + 36,
                    w: bw,
                    h: 32,
                };
                draw_pill(&mut canvas, &mut texts, &mut s.hits, rc, label, act, sel);
            }
            // Row 2: Custom character selector (< [current custom name] >)
            let row2_y = cy + 78;
            let arrow_w = 34;
            let prev_rc = HitRect {
                x: inner_x + 12,
                y: row2_y,
                w: arrow_w,
                h: 32,
            };
            let next_rc = HitRect {
                x: inner_x + inner_w - 12 - arrow_w,
                y: row2_y,
                w: arrow_w,
                h: 32,
            };
            let mid_rc = HitRect {
                x: prev_rc.x + prev_rc.w + 6,
                y: row2_y,
                w: (next_rc.x - 6 - (prev_rc.x + prev_rc.w + 6)).max(60),
                h: 32,
            };
            draw_pill(
                &mut canvas,
                &mut texts,
                &mut s.hits,
                prev_rc,
                "◀",
                SettingsAction::CharCustomPrev,
                false,
            );
            let is_custom_sel = s.draft.character_id.starts_with("custom:");
            let custom_label = if is_custom_sel {
                format!("外部: {}", captain_name(&s.draft.character_id))
            } else if s.custom_chars.is_empty() {
                "外部立ち絵なし（下のボタンから追加）".to_owned()
            } else {
                format!("◀ ▶ で外部立ち絵を選択（{}件）", s.custom_chars.len())
            };
            canvas.fill_rounded_rect(
                mid_rc.x,
                mid_rc.y,
                mid_rc.w,
                mid_rc.h,
                8.0,
                if is_custom_sel {
                    theme.strong_surface
                } else {
                    theme.input
                },
            );
            canvas.stroke_rounded_rect(
                mid_rc.x,
                mid_rc.y,
                mid_rc.w,
                mid_rc.h,
                8.0,
                1.0,
                if is_custom_sel {
                    theme.gold
                } else {
                    theme.border
                },
            );
            texts.push(TextDraw {
                text: custom_label,
                rect: HitRect {
                    x: mid_rc.x + 8,
                    y: mid_rc.y,
                    w: mid_rc.w - 16,
                    h: mid_rc.h,
                },
                color: theme.fg,
                font_size: 12,
                bold: is_custom_sel,
                flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            });
            draw_pill(
                &mut canvas,
                &mut texts,
                &mut s.hits,
                next_rc,
                "▶",
                SettingsAction::CharCustomNext,
                false,
            );

            // Row 3: Import PNG / Import Folder / Remove
            let row3_y = cy + 120;
            let b3w = (inner_w - 24 - 12) / 3;
            draw_pill(
                &mut canvas,
                &mut texts,
                &mut s.hits,
                HitRect {
                    x: inner_x + 12,
                    y: row3_y,
                    w: b3w,
                    h: 32,
                },
                "PNGを追加...",
                SettingsAction::ImportPng,
                false,
            );
            draw_pill(
                &mut canvas,
                &mut texts,
                &mut s.hits,
                HitRect {
                    x: inner_x + 12 + b3w + 6,
                    y: row3_y,
                    w: b3w,
                    h: 32,
                },
                "フォルダ取込...",
                SettingsAction::ImportFolder,
                false,
            );
            draw_pill(
                &mut canvas,
                &mut texts,
                &mut s.hits,
                HitRect {
                    x: inner_x + 12 + (b3w + 6) * 2,
                    y: row3_y,
                    w: b3w,
                    h: 32,
                },
                "選択中を削除",
                SettingsAction::RemoveCustomChar,
                false,
            );
        }
        cy += char_sec_h + 12;

        // --- Voice / External TTS Section ---
        let unified = s
            .voicevox_speakers
            .iter()
            .any(|entry| entry.source.unified());
        let voice_sec_h = if s.draft.voice_enabled && s.draft.voice_engine == "voicevox" {
            if unified { 250 } else { 210 }
        } else {
            124
        };
        if cy + voice_sec_h > content_top && cy < footer_y - 8 {
            canvas.fill_rounded_rect(inner_x, cy, inner_w, voice_sec_h, 10.0, theme.muted_surface);
            canvas.stroke_rounded_rect(inner_x, cy, inner_w, voice_sec_h, 10.0, 1.0, theme.line);
            texts.push(TextDraw {
                text: "音声（外部ボイス・読み上げ）".to_owned(),
                rect: HitRect {
                    x: inner_x + 12,
                    y: cy + 10,
                    w: inner_w - 24,
                    h: 20,
                },
                color: theme.gold,
                font_size: 13,
                bold: true,
                flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
            });
            let vw = (inner_w - 24 - 12) / 3;
            draw_pill(
                &mut canvas,
                &mut texts,
                &mut s.hits,
                HitRect {
                    x: inner_x + 12,
                    y: cy + 36,
                    w: vw,
                    h: 32,
                },
                "オフ",
                SettingsAction::VoiceOff,
                !s.draft.voice_enabled,
            );
            draw_pill(
                &mut canvas,
                &mut texts,
                &mut s.hits,
                HitRect {
                    x: inner_x + 12 + vw + 6,
                    y: cy + 36,
                    w: vw,
                    h: 32,
                },
                "OS音声 (SAPI)",
                SettingsAction::VoiceOs,
                s.draft.voice_enabled && s.draft.voice_engine != "voicevox",
            );
            draw_pill(
                &mut canvas,
                &mut texts,
                &mut s.hits,
                HitRect {
                    x: inner_x + 12 + (vw + 6) * 2,
                    y: cy + 36,
                    w: vw,
                    h: 32,
                },
                if crate::windows_voice::aiv_port().is_some() {
                    "外部音声"
                } else {
                    "VOICEVOX (外部)"
                },
                SettingsAction::VoiceVoicevox,
                s.draft.voice_enabled && s.draft.voice_engine == "voicevox",
            );

            if s.draft.voice_enabled && s.draft.voice_engine == "voicevox" {
                let r2y = cy + 78;
                let pw = (inner_w - 24 - 18) / 4;
                draw_pill(
                    &mut canvas,
                    &mut texts,
                    &mut s.hits,
                    HitRect {
                        x: inner_x + 12,
                        y: r2y,
                        w: pw,
                        h: 30,
                    },
                    ":50021",
                    SettingsAction::VoicePort50021,
                    s.draft.voice_choices.active == Some(VoiceSource::Direct)
                        && s.draft.voicevox_origin.ends_with(":50021"),
                );
                draw_pill(
                    &mut canvas,
                    &mut texts,
                    &mut s.hits,
                    HitRect {
                        x: inner_x + 12 + pw + 6,
                        y: r2y,
                        w: pw,
                        h: 30,
                    },
                    ":50022",
                    SettingsAction::VoicePort50022,
                    s.draft.voice_choices.active == Some(VoiceSource::Direct)
                        && s.draft.voicevox_origin.ends_with(":50022"),
                );
                draw_pill(
                    &mut canvas,
                    &mut texts,
                    &mut s.hits,
                    HitRect {
                        x: inner_x + 12 + (pw + 6) * 2,
                        y: r2y,
                        w: pw,
                        h: 30,
                    },
                    ":50121",
                    SettingsAction::VoicePort50121,
                    s.draft.voice_choices.active == Some(VoiceSource::Direct)
                        && s.draft.voicevox_origin.ends_with(":50121"),
                );
                draw_pill(
                    &mut canvas,
                    &mut texts,
                    &mut s.hits,
                    HitRect {
                        x: inner_x + 12 + (pw + 6) * 3,
                        y: r2y,
                        w: pw,
                        h: 30,
                    },
                    "話者取得",
                    SettingsAction::VoiceFetchSpeakers,
                    false,
                );

                let mut r3y = cy + 118;
                if unified {
                    for (i, source) in [
                        VoiceSource::Aivoice1,
                        VoiceSource::Aivoice2,
                        VoiceSource::Voicevox,
                    ]
                    .into_iter()
                    .filter(|source| {
                        s.voicevox_speakers
                            .iter()
                            .any(|entry| entry.source == *source)
                    })
                    .enumerate()
                    {
                        draw_pill(
                            &mut canvas,
                            &mut texts,
                            &mut s.hits,
                            HitRect {
                                x: inner_x + 12 + (vw + 6) * i as i32,
                                y: r3y,
                                w: vw,
                                h: 30,
                            },
                            source.label(),
                            SettingsAction::VoiceSource(source),
                            s.draft.voice_choices.active == Some(source),
                        );
                    }
                    r3y += 40;
                }
                let aw = 34;
                let sp_prev = HitRect {
                    x: inner_x + 12,
                    y: r3y,
                    w: aw,
                    h: 32,
                };
                let sp_next = HitRect {
                    x: inner_x + inner_w - 12 - aw,
                    y: r3y,
                    w: aw,
                    h: 32,
                };
                let sp_mid = HitRect {
                    x: sp_prev.x + sp_prev.w + 6,
                    y: r3y,
                    w: (sp_next.x - 6 - (sp_prev.x + sp_prev.w + 6)).max(60),
                    h: 32,
                };
                draw_pill(
                    &mut canvas,
                    &mut texts,
                    &mut s.hits,
                    sp_prev,
                    "◀",
                    SettingsAction::VoiceSpeakerPrev,
                    false,
                );
                let sp_label = s
                    .voicevox_speakers
                    .iter()
                    .find(|entry| {
                        entry.id == s.draft.voicevox_style_id
                            && Some(entry.source) == s.draft.voice_choices.active
                    })
                    .map(|entry| format!("{}  #{}", entry.label, entry.id))
                    .unwrap_or_else(|| match s.draft.voice_choices.active {
                        Some(source) => format!(
                            "{} #{}（話者取得で一覧読込）",
                            source.label(),
                            s.draft.voicevox_style_id
                        ),
                        None => "話者を取得してください".to_owned(),
                    });
                canvas.fill_rounded_rect(sp_mid.x, sp_mid.y, sp_mid.w, sp_mid.h, 8.0, theme.input);
                canvas.stroke_rounded_rect(
                    sp_mid.x,
                    sp_mid.y,
                    sp_mid.w,
                    sp_mid.h,
                    8.0,
                    1.0,
                    theme.border,
                );
                texts.push(TextDraw {
                    text: sp_label,
                    rect: HitRect {
                        x: sp_mid.x + 8,
                        y: sp_mid.y,
                        w: sp_mid.w - 16,
                        h: sp_mid.h,
                    },
                    color: theme.fg,
                    font_size: 12,
                    bold: false,
                    flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                });
                draw_pill(
                    &mut canvas,
                    &mut texts,
                    &mut s.hits,
                    sp_next,
                    "▶",
                    SettingsAction::VoiceSpeakerNext,
                    false,
                );

                draw_pill(
                    &mut canvas,
                    &mut texts,
                    &mut s.hits,
                    HitRect {
                        x: inner_x + 12,
                        y: r3y + 44,
                        w: 130,
                        h: 32,
                    },
                    "テスト再生",
                    SettingsAction::VoiceTestSpeak,
                    false,
                );
                if let Some(port) = crate::windows_voice::aiv_port() {
                    draw_pill(
                        &mut canvas,
                        &mut texts,
                        &mut s.hits,
                        HitRect {
                            x: inner_x + 148,
                            y: r3y + 44,
                            w: 158,
                            h: 32,
                        },
                        &format!("Bridge :{port}"),
                        SettingsAction::VoicePortAiv,
                        s.draft.voice_choices.active != Some(VoiceSource::Direct)
                            && s.draft.voicevox_origin.ends_with(&format!(":{port}")),
                    );
                }
            } else {
                draw_pill(
                    &mut canvas,
                    &mut texts,
                    &mut s.hits,
                    HitRect {
                        x: inner_x + 12,
                        y: cy + 78,
                        w: 130,
                        h: 32,
                    },
                    "テスト再生",
                    SettingsAction::VoiceTestSpeak,
                    false,
                );
            }
        }
        cy += voice_sec_h + 12;

        cy = draw_section(
            &mut canvas,
            &mut texts,
            &mut s.hits,
            &format!(
                "キャラクターサイズ（現在 {}px / 64-512）",
                s.draft.character_size
            ),
            &[
                ("-16", SettingsAction::SizeDec, false),
                (
                    "小 160",
                    SettingsAction::SizeSmall,
                    s.draft.character_size == 160,
                ),
                (
                    "標準 220",
                    SettingsAction::SizeMedium,
                    s.draft.character_size == 220,
                ),
                (
                    "大 280",
                    SettingsAction::SizeLarge,
                    s.draft.character_size == 280,
                ),
                ("+16", SettingsAction::SizeInc, false),
            ],
            cy,
        );

        cy = draw_section(
            &mut canvas,
            &mut texts,
            &mut s.hits,
            "モーション・配置",
            &[
                (
                    "常時浮遊",
                    SettingsAction::ToggleFloating,
                    s.draft.idle_floating,
                ),
                (
                    "ロゴ回転",
                    SettingsAction::ToggleIconRotation,
                    s.draft.icon_rotation,
                ),
                (
                    "動きを抑える",
                    SettingsAction::ToggleReducedMotion,
                    s.draft.reduced_motion,
                ),
                (
                    "OS設定追従",
                    SettingsAction::ToggleFollowSystemMotion,
                    s.draft.follow_system_motion,
                ),
                ("位置リセット", SettingsAction::ResetPosition, false),
            ],
            cy,
        );

        cy = draw_section(
            &mut canvas,
            &mut texts,
            &mut s.hits,
            "通知・全画面動作",
            &[
                (
                    "全画面時通知抑制",
                    SettingsAction::ToggleQuietFullscreen,
                    s.draft.quiet_fullscreen,
                ),
                (
                    "全画面時非表示",
                    SettingsAction::ToggleHideFullscreen,
                    s.draft.hide_on_fullscreen,
                ),
                ("通知ミュート", SettingsAction::ToggleMute, s.draft.mute),
                (
                    "他マシン通知",
                    SettingsAction::ToggleRemoteNotifications,
                    s.draft.remote_notifications,
                ),
            ],
            cy,
        );

        cy = draw_section(
            &mut canvas,
            &mut texts,
            &mut s.hits,
            "ボイス追加設定",
            &[
                (
                    "内蔵CORE",
                    SettingsAction::VoiceCore,
                    s.draft.voice_enabled && s.draft.voice_engine == "core",
                ),
                (
                    "立ち絵連動",
                    SettingsAction::ToggleVoiceFollowChar,
                    s.draft.voice_follow_character,
                ),
                ("読上げ停止", SettingsAction::VoiceStop, false),
            ],
            cy,
        );

        cy = draw_section(
            &mut canvas,
            &mut texts,
            &mut s.hits,
            "プラグインの機能・権限",
            &[
                (
                    "外部キャラ",
                    SettingsAction::TogglePluginChars,
                    s.draft.allow_plugin_characters,
                ),
                (
                    "専用ビュー",
                    SettingsAction::TogglePluginViews,
                    s.draft.allow_plugin_views,
                ),
                (
                    "プラグイン操作",
                    SettingsAction::TogglePluginActions,
                    s.draft.allow_plugin_actions,
                ),
            ],
            cy,
        );

        cy = draw_section(
            &mut canvas,
            &mut texts,
            &mut s.hits,
            "音声入力・文字起こし",
            &[
                (
                    "有効",
                    SettingsAction::ToggleTranscriptionEnabled,
                    s.draft.transcription_enabled,
                ),
                (
                    "エージェント",
                    SettingsAction::TranscriptionAgent,
                    s.draft.transcription_provider == "agent",
                ),
                (
                    "ローカル(Whisper)",
                    SettingsAction::TranscriptionLocal,
                    s.draft.transcription_provider == "local",
                ),
            ],
            cy,
        );

        cy = draw_section(
            &mut canvas,
            &mut texts,
            &mut s.hits,
            &format!("画像理解・OCR（言語: {}）", s.draft.ocr_language),
            &[
                (
                    "有効",
                    SettingsAction::ToggleOcrEnabled,
                    s.draft.ocr_enabled,
                ),
                (
                    "ローカルOCR",
                    SettingsAction::OcrLocal,
                    s.draft.ocr_provider == "local",
                ),
                (
                    "エージェント",
                    SettingsAction::OcrAgent,
                    s.draft.ocr_provider == "agent",
                ),
                ("言語切替", SettingsAction::CycleOcrLang, false),
            ],
            cy,
        );

        cy = draw_section(
            &mut canvas,
            &mut texts,
            &mut s.hits,
            "ウィンドウ表示順",
            &[
                (
                    "常に手前に表示",
                    SettingsAction::LayerFront,
                    s.draft.window_layer == "front",
                ),
                (
                    "通常",
                    SettingsAction::LayerNormal,
                    s.draft.window_layer != "front",
                ),
            ],
            cy,
        );

        // Server info card (with paste-URL edit button)
        let info_h = 84;
        if cy + info_h > content_top && cy < footer_y - 8 {
            canvas.fill_rounded_rect(inner_x, cy, inner_w, info_h, 10.0, theme.muted_surface);
            canvas.stroke_rounded_rect(inner_x, cy, inner_w, info_h, 10.0, 1.0, theme.line);
            texts.push(TextDraw {
                text: "接続先操舵室".to_owned(),
                rect: HitRect {
                    x: inner_x + 12,
                    y: cy + 10,
                    w: inner_w - 170,
                    h: 20,
                },
                color: theme.gold,
                font_size: 13,
                bold: true,
                flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
            });
            draw_pill(
                &mut canvas,
                &mut texts,
                &mut s.hits,
                HitRect {
                    x: inner_x + inner_w - 156,
                    y: cy + 8,
                    w: 144,
                    h: 24,
                },
                "クリップボードからURL貼付",
                SettingsAction::PasteServerUrl,
                false,
            );
            texts.push(TextDraw {
                text: s.draft.server_url.as_deref().unwrap_or("未設定").to_owned(),
                rect: HitRect {
                    x: inner_x + 12,
                    y: cy + 40,
                    w: inner_w - 24,
                    h: 24,
                },
                color: theme.fg,
                font_size: 13,
                bold: false,
                flags: DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            });
        }
        cy += info_h + 12;

        // Clip scrolled body texts cleanly so they never bleed over header or footer
        texts.retain(|t| {
            let in_header = t.rect.y + t.rect.h <= content_top;
            let in_footer = t.rect.y >= footer_y;
            let in_viewport = t.rect.y >= content_top - 2 && t.rect.y + t.rect.h <= footer_y - 4;
            in_header || in_footer || in_viewport
        });

        let total_h = cy - start_y;
        s.max_scroll = (total_h - content_h).max(0);
        s.scroll_y = s.scroll_y.clamp(0, s.max_scroll);

        // Mask header & footer cleanly over scrolled content
        canvas.fill_rounded_rect(6, 6, w - 12, content_top - 8, 18.0, theme.bg);
        canvas.fill_rounded_rect(6, footer_y - 8, w - 12, h - footer_y + 2, 16.0, theme.bg);
        if s.hover == Some(SettingsAction::Minimize) {
            canvas.fill_rounded_rect(min_rc.x, min_rc.y, min_rc.w, min_rc.h, 6.0, theme.surface);
        }
        if s.hover == Some(SettingsAction::Close) {
            canvas.fill_rounded_rect(
                close_rc.x,
                close_rc.y,
                close_rc.w,
                close_rc.h,
                6.0,
                theme.close_hover,
            );
        }

        // Scrollbar
        let sb_x = w - 18;
        canvas.fill_rounded_rect(sb_x, content_top, 6, content_h, 3.0, theme.input);
        if s.max_scroll > 0 {
            let ratio = content_h as f32 / total_h.max(1) as f32;
            let thumb_h = ((content_h as f32 * ratio).round() as i32).clamp(28, content_h);
            let thumb_y = content_top
                + ((content_h - thumb_h) as f32 * (s.scroll_y as f32 / s.max_scroll as f32)).round()
                    as i32;
            canvas.fill_rounded_rect(sb_x, thumb_y, 6, thumb_h, 3.0, theme.button_bg);
            s.scrollbar_track = Some((
                HitRect {
                    x: sb_x - 4,
                    y: content_top,
                    w: 14,
                    h: content_h,
                },
                thumb_h,
            ));
        } else {
            s.scrollbar_track = None;
        }

        // Footer Save + 操舵室を開く + status
        let fy = footer_y;
        let save_rc = HitRect {
            x: inner_x,
            y: fy,
            w: 108,
            h: 34,
        };
        let save_bg = if s.hover == Some(SettingsAction::Save) {
            theme.gold
        } else {
            theme.button_bg
        };
        canvas.fill_rounded_rect(save_rc.x, save_rc.y, save_rc.w, save_rc.h, 8.0, save_bg);
        texts.push(TextDraw {
            text: "保存して適用".to_owned(),
            rect: save_rc,
            color: theme.button_fg,
            font_size: 13,
            bold: true,
            flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        });
        s.hits.push((save_rc, SettingsAction::Save));

        let open_rc = HitRect {
            x: save_rc.x + save_rc.w + 8,
            y: fy,
            w: 108,
            h: 34,
        };
        canvas.fill_rounded_rect(
            open_rc.x,
            open_rc.y,
            open_rc.w,
            open_rc.h,
            8.0,
            if s.hover == Some(SettingsAction::OpenBrowser) {
                theme.strong_surface
            } else {
                theme.surface
            },
        );
        texts.push(TextDraw {
            text: "操舵室を開く".to_owned(),
            rect: open_rc,
            color: theme.fg,
            font_size: 12,
            bold: false,
            flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        });
        s.hits.push((open_rc, SettingsAction::OpenBrowser));

        if !s.status_text.is_empty() {
            texts.push(TextDraw {
                text: s.status_text.clone(),
                rect: HitRect {
                    x: open_rc.x + open_rc.w + 10,
                    y: fy + 6,
                    w: (w - 32 - open_rc.x - open_rc.w).max(60),
                    h: 24,
                },
                color: theme.gold,
                font_size: 12,
                bold: false,
                flags: DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            });
        }

        canvas.stroke_rounded_rect(4, 4, w - 8, h - 8, 20.0, 2.0, theme.gold);
        unsafe { present_layered(s.hwnd, &canvas, &texts, None) };
    });
}

fn apply_settings_draft() {
    let (applied, cb) = UI.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(ui) = guard.as_mut() else {
            return (None, None);
        };
        let Some(s) = ui.settings.as_mut() else {
            return (None, None);
        };
        if s.draft.voice_enabled && s.draft.voice_engine == "voicevox" {
            if let Err(e) = s
                .draft
                .voice_choices
                .validate_origin(&s.draft.voicevox_origin, crate::windows_voice::aiv_port())
            {
                s.status_text = e.message().to_owned();
                return (None, None);
            }
            if s.draft.voice_choices.active.is_none() {
                s.status_text = "保存前に話者を取得してください。".to_owned();
                return (None, None);
            }
        }
        match save_native_preferences(&s.draft) {
            Ok(()) => {
                ui.prefs = s.draft.clone();
                s.status_text = "設定を保存しました。".to_owned();
                if let Some(b) = ui.bubble.as_mut() {
                    let theme = Theme::for_prefs(&ui.prefs);
                    if !b.edit_bg_brush.is_null() {
                        unsafe { DeleteObject(b.edit_bg_brush) };
                    }
                    b.edit_bg_brush = unsafe { CreateSolidBrush(colorref(theme.input)) };
                    let z = if ui.prefs.window_layer == "front" {
                        HWND_TOPMOST
                    } else {
                        HWND_NOTOPMOST
                    };
                    unsafe {
                        SetWindowPos(
                            b.hwnd,
                            z,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                        SetWindowPos(
                            b.edit_host,
                            z,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                        windows_sys::Win32::Graphics::Gdi::InvalidateRect(b.edit_host, null(), 1);
                        windows_sys::Win32::Graphics::Gdi::InvalidateRect(b.edit_ctrl, null(), 1);
                    }
                }
                (Some(ui.prefs.clone()), ui.on_prefs_applied)
            }
            Err(e) => {
                s.status_text = e;
                (None, None)
            }
        }
    });
    if let (Some(prefs), Some(cb)) = (applied, cb) {
        cb(&prefs);
    }
    redraw_settings();
    redraw_bubble();
    redraw_tools();
    crate::windows_terminal_ui::repaint_all_terminal_windows();
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TEST_VOICE_DONE => {
            UI.with(|cell| {
                if let Some(s) = cell
                    .borrow_mut()
                    .as_mut()
                    .and_then(|ui| ui.settings.as_mut())
                    && wparam == VOICE_TEST_ID.load(Ordering::Acquire)
                    && s.status_text == VOICE_TEST_PENDING
                {
                    s.status_text = match lparam {
                        1 => "テスト再生が完了しました。",
                        2 => "テスト再生を停止しました。",
                        _ => "テスト再生に失敗しました。話者・接続先・音声出力を確認してください。",
                    }
                    .to_owned();
                }
            });
            redraw_settings();
            0
        }
        WM_SPEAKERS_READY => {
            handle_speakers_ready();
            0
        }
        WM_LBUTTONDOWN => {
            let scale = dpi_scale(hwnd);
            let y = px_to_dip(((lparam >> 16) & 0xFFFF) as i16 as i32, scale);
            let x = px_to_dip((lparam & 0xFFFF) as i16 as i32, scale);
            let started_scroll = UI.with(|cell| {
                let mut guard = cell.borrow_mut();
                let Some(s) = guard.as_mut().and_then(|ui| ui.settings.as_mut()) else {
                    return false;
                };
                if s.max_scroll > 0
                    && let Some((track, thumb_h)) = s.scrollbar_track
                    && track.contains(x, y)
                {
                    s.scrollbar_dragging = true;
                    s.scroll_y = scroll_y_from_pointer(y, track, thumb_h, s.max_scroll);
                    return true;
                }
                false
            });
            if started_scroll {
                unsafe { SetCapture(hwnd) };
                redraw_settings();
                return 0;
            }
            let (resize_edge, is_hit) = UI.with(|cell| {
                let guard = cell.borrow();
                let Some(s) = guard.as_ref().and_then(|ui| ui.settings.as_ref()) else {
                    return (None, false);
                };
                let edge = hit_window_resize(x, y, s.width, s.height);
                let hit = s.hits.iter().any(|(rc, _)| rc.contains(x, y));
                (edge, hit)
            });
            if let Some(edge) = resize_edge {
                let mut cursor: POINT = unsafe { zeroed() };
                let mut wr: RECT = unsafe { zeroed() };
                unsafe {
                    GetCursorPos(&mut cursor);
                    GetWindowRect(hwnd, &mut wr);
                    SetCapture(hwnd);
                }
                UI.with(|cell| {
                    if let Some(s) = cell
                        .borrow_mut()
                        .as_mut()
                        .and_then(|ui| ui.settings.as_mut())
                    {
                        s.resizing = Some(edge);
                        s.drag_start_cursor = cursor;
                        s.resize_start_rect = wr;
                    }
                });
            } else if !is_hit && y <= 50 {
                let mut cursor: POINT = unsafe { zeroed() };
                let mut wr: RECT = unsafe { zeroed() };
                unsafe {
                    GetCursorPos(&mut cursor);
                    GetWindowRect(hwnd, &mut wr);
                    SetCapture(hwnd);
                }
                UI.with(|cell| {
                    if let Some(s) = cell
                        .borrow_mut()
                        .as_mut()
                        .and_then(|ui| ui.settings.as_mut())
                    {
                        s.dragging = true;
                        s.drag_start_cursor = cursor;
                        s.drag_start_win = POINT {
                            x: wr.left,
                            y: wr.top,
                        };
                    }
                });
            }
            0
        }
        WM_MOUSEMOVE => {
            let scale = dpi_scale(hwnd);
            let y_dip = px_to_dip(((lparam >> 16) & 0xFFFF) as i16 as i32, scale);
            let scrolled = UI.with(|cell| {
                let mut guard = cell.borrow_mut();
                let Some(s) = guard.as_mut().and_then(|ui| ui.settings.as_mut()) else {
                    return false;
                };
                if s.scrollbar_dragging
                    && let Some((track, thumb_h)) = s.scrollbar_track
                {
                    s.scroll_y = scroll_y_from_pointer(y_dip, track, thumb_h, s.max_scroll);
                    return true;
                }
                false
            });
            if scrolled {
                redraw_settings();
                return 0;
            }
            let resized = UI.with(|cell| {
                let mut guard = cell.borrow_mut();
                let s = guard.as_mut()?.settings.as_mut()?;
                let edge = s.resizing?;
                let mut cursor: POINT = unsafe { zeroed() };
                unsafe { GetCursorPos(&mut cursor) };
                let next = compute_resized_rect(
                    s.resize_start_rect,
                    edge,
                    cursor.x - s.drag_start_cursor.x,
                    cursor.y - s.drag_start_cursor.y,
                    dip_to_px(360, scale),
                    dip_to_px(360, scale),
                );
                let nw = next.right - next.left;
                let nh = next.bottom - next.top;
                s.width = px_to_dip(nw, scale).max(300);
                s.height = px_to_dip(nh, scale).max(300);
                Some((next.left, next.top, nw, nh))
            });
            if let Some((nx, ny, nw, nh)) = resized {
                unsafe {
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        nx,
                        ny,
                        nw,
                        nh,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                redraw_settings();
                return 0;
            }
            let move_pos = UI.with(|cell| {
                let guard = cell.borrow();
                let s = guard.as_ref()?.settings.as_ref()?;
                if !s.dragging {
                    return None;
                }
                let mut cursor: POINT = unsafe { zeroed() };
                unsafe { GetCursorPos(&mut cursor) };
                Some((
                    s.drag_start_win.x + (cursor.x - s.drag_start_cursor.x),
                    s.drag_start_win.y + (cursor.y - s.drag_start_cursor.y),
                ))
            });
            if let Some((nx, ny)) = move_pos {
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
                return 0;
            }
            let x = px_to_dip((lparam & 0xFFFF) as i16 as i32, scale);
            let y = px_to_dip(((lparam >> 16) & 0xFFFF) as i16 as i32, scale);
            let (changed, over_btn, edge) = UI.with(|cell| {
                let mut guard = cell.borrow_mut();
                let Some(s) = guard.as_mut().and_then(|ui| ui.settings.as_mut()) else {
                    return (false, false, None);
                };
                let edge = hit_window_resize(x, y, s.width, s.height);
                let next = if edge.is_some() {
                    None
                } else {
                    s.hits
                        .iter()
                        .rev()
                        .find(|(rc, _)| rc.contains(x, y))
                        .map(|(_, a)| *a)
                };
                let changed = next != s.hover;
                s.hover = next;
                (changed, next.is_some(), edge)
            });
            unsafe {
                let cur = if let Some(e) = edge {
                    cursor_for_resize(e)
                } else if over_btn {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                SetCursor(LoadCursorW(null_mut(), cur));
            }
            if changed {
                redraw_settings();
            }
            0
        }
        WM_LBUTTONUP => {
            let was_dragging = UI.with(|cell| {
                let mut guard = cell.borrow_mut();
                if let Some(s) = guard.as_mut().and_then(|ui| ui.settings.as_mut()) {
                    let d = s.dragging || s.scrollbar_dragging || s.resizing.take().is_some();
                    s.dragging = false;
                    s.scrollbar_dragging = false;
                    d
                } else {
                    false
                }
            });
            if was_dragging {
                unsafe { ReleaseCapture() };
                return 0;
            }
            let scale = dpi_scale(hwnd);
            let x = px_to_dip((lparam & 0xFFFF) as i16 as i32, scale);
            let y = px_to_dip(((lparam >> 16) & 0xFFFF) as i16 as i32, scale);
            let action = UI.with(|cell| {
                let guard = cell.borrow();
                let s = guard.as_ref()?.settings.as_ref()?;
                s.hits
                    .iter()
                    .rev()
                    .find(|(rc, _)| rc.contains(x, y))
                    .map(|(_, a)| *a)
            });
            if let Some(act) = action {
                match act {
                    SettingsAction::Close => unsafe {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    },
                    SettingsAction::Minimize => unsafe {
                        ShowWindow(hwnd, SW_MINIMIZE);
                    },
                    SettingsAction::ThemeDark => {
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                s.draft.appearance = "dark".to_owned();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ThemeLight => {
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                s.draft.appearance = "light".to_owned();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::CharFemale => {
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                s.draft.character_id = "captain-female".to_owned();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::CharMale => {
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                s.draft.character_id = "captain-male".to_owned();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::CharRobot => {
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                s.draft.character_id = "captain-robot".to_owned();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::CharSodaIcon => {
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                s.draft.character_id = "sodashitsu-icon".to_owned();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::CharCustomPrev | SettingsAction::CharCustomNext => {
                        let step: isize = if act == SettingsAction::CharCustomNext {
                            1
                        } else {
                            -1
                        };
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                                && !s.custom_chars.is_empty()
                            {
                                let len = s.custom_chars.len() as isize;
                                let cur_idx = s
                                    .draft
                                    .character_id
                                    .strip_prefix("custom:")
                                    .and_then(|id| s.custom_chars.iter().position(|c| c.id == id))
                                    .map(|i| i as isize)
                                    .unwrap_or(if step > 0 { -1 } else { 0 });
                                let next_idx = ((cur_idx + step).rem_euclid(len)) as usize;
                                s.draft.character_id =
                                    format!("custom:{}", s.custom_chars[next_idx].id);
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ImportPng => {
                        if let Some(path) = pick_png_file(hwnd) {
                            let res = fs::read(&path)
                                .map_err(|e| format!("ファイル読込失敗: {e}"))
                                .and_then(|bytes| {
                                    let stem = path
                                        .file_stem()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("custom")
                                        .to_owned();
                                    add_custom_character_from_png(&stem, &stem, &bytes)
                                });
                            UI.with(|cell| {
                                if let Some(s) = cell
                                    .borrow_mut()
                                    .as_mut()
                                    .and_then(|ui| ui.settings.as_mut())
                                {
                                    match res {
                                        Ok(added) => {
                                            s.custom_chars = list_custom_characters();
                                            s.draft.character_id = format!("custom:{}", added.id);
                                            s.status_text = format!(
                                                "立ち絵「{}」を追加しました。保存して適用してください。",
                                                added.name
                                            );
                                        }
                                        Err(e) => s.status_text = e,
                                    }
                                }
                            });
                            redraw_settings();
                        }
                    }
                    SettingsAction::ImportFolder => {
                        if let Some(dir) = pick_folder(hwnd) {
                            let res = import_folder_characters(&dir);
                            UI.with(|cell| {
                                if let Some(s) = cell
                                    .borrow_mut()
                                    .as_mut()
                                    .and_then(|ui| ui.settings.as_mut())
                                {
                                    match res {
                                        Ok(added) => {
                                            s.custom_chars = list_custom_characters();
                                            if let Some(first) = added.first() {
                                                s.draft.character_id =
                                                    format!("custom:{}", first.id);
                                            }
                                            s.status_text = format!(
                                                "{}件の立ち絵を取り込みました。保存して適用してください。",
                                                added.len()
                                            );
                                        }
                                        Err(e) => s.status_text = e,
                                    }
                                }
                            });
                            redraw_settings();
                        }
                    }
                    SettingsAction::RemoveCustomChar => {
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                match remove_custom_character(&s.draft.character_id) {
                                    Ok(true) => {
                                        s.custom_chars = list_custom_characters();
                                        s.draft.character_id = "captain-female".to_owned();
                                        s.status_text = "外部立ち絵を削除しました。".to_owned();
                                    }
                                    Ok(false) => {
                                        s.status_text =
                                            "削除する外部立ち絵を選択してください。".to_owned();
                                    }
                                    Err(e) => s.status_text = e,
                                }
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::SizeSmall
                    | SettingsAction::SizeMedium
                    | SettingsAction::SizeLarge => {
                        let sz = match act {
                            SettingsAction::SizeSmall => 160,
                            SettingsAction::SizeLarge => 280,
                            _ => 220,
                        };
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                s.draft.character_size = sz;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ToggleFloating => {
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                s.draft.idle_floating = !s.draft.idle_floating;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ToggleHideFullscreen => {
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                s.draft.hide_on_fullscreen = !s.draft.hide_on_fullscreen;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::VoiceOff => {
                        stop_voice_playback();
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                s.draft.voice_enabled = false;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::VoiceOs => {
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                s.draft.voice_enabled = true;
                                s.draft.voice_engine = "os".to_owned();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::VoiceVoicevox => {
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                s.draft.voice_enabled = true;
                                s.draft.voice_engine = "voicevox".to_owned();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::VoicePort50021
                    | SettingsAction::VoicePort50022
                    | SettingsAction::VoicePort50121
                    | SettingsAction::VoicePortAiv => {
                        let port = match act {
                            SettingsAction::VoicePort50022 => 50022,
                            SettingsAction::VoicePort50121 => 50121,
                            SettingsAction::VoicePortAiv => {
                                crate::windows_voice::aiv_port().unwrap_or(0)
                            }
                            _ => 50021,
                        };
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                                && s.draft.voice_choices.switch_port(
                                    &mut s.draft.voicevox_origin,
                                    &mut s.draft.voicevox_style_id,
                                    port,
                                    crate::windows_voice::aiv_port(),
                                )
                            {
                                invalidate_speaker_request();
                                s.voicevox_speakers.clear();
                                s.status_text = "接続先の話者を取得してください。".to_owned();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::VoiceFetchSpeakers => {
                        // A standalone settings window has no portrait to relay the reply.
                        let settings_raw = hwnd as usize;
                        let origin = UI.with(|cell| {
                            let mut guard = cell.borrow_mut();
                            let s = guard.as_mut()?.settings.as_mut()?;
                            if let Err(e) = s.draft.voice_choices.validate_origin(
                                &s.draft.voicevox_origin,
                                crate::windows_voice::aiv_port(),
                            ) {
                                s.status_text = e.message().to_owned();
                                return None;
                            }
                            s.status_text = "外部音声の話者を取得しています...".to_owned();
                            Some(s.draft.voicevox_origin.clone())
                        });
                        redraw_settings();
                        if let Some(origin) = origin {
                            let generation = invalidate_speaker_request();
                            std::thread::spawn(move || {
                                let res = crate::windows_voice::external_speakers(&origin)
                                    .map_err(|e| e.message().to_owned());
                                if let Ok(mut sp) = PENDING_SPEAKERS.lock()
                                    && SPEAKERS_GEN.load(Ordering::Acquire) == generation
                                {
                                    *sp = Some(res);
                                    unsafe {
                                        PostMessageW(settings_raw as HWND, WM_SPEAKERS_READY, 0, 0);
                                    }
                                }
                            });
                        }
                    }
                    SettingsAction::VoiceSource(source) => {
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                s.select_engine(source);
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::VoiceSpeakerPrev | SettingsAction::VoiceSpeakerNext => {
                        let step: isize = if act == SettingsAction::VoiceSpeakerNext {
                            1
                        } else {
                            -1
                        };
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                let active = s.draft.voice_choices.active;
                                let ids: Vec<_> = s
                                    .voicevox_speakers
                                    .iter()
                                    .filter(|entry| Some(entry.source) == active)
                                    .map(|entry| entry.id)
                                    .collect();
                                if ids.is_empty() {
                                    if active == Some(VoiceSource::Direct) {
                                        s.draft.voicevox_style_id = s
                                            .draft
                                            .voicevox_style_id
                                            .saturating_add_signed(step as i32)
                                            .min(i32::MAX as u32);
                                    } else {
                                        s.status_text = "先に話者を取得してください。".to_owned();
                                    }
                                } else {
                                    let cur = ids
                                        .iter()
                                        .position(|id| *id == s.draft.voicevox_style_id)
                                        .unwrap_or(0);
                                    let idx = (cur as isize + step).rem_euclid(ids.len() as isize)
                                        as usize;
                                    s.draft.voicevox_style_id = ids[idx];
                                    s.status_text = "選択した話者をテスト再生できます。".to_owned();
                                }
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::VoiceTestSpeak => {
                        let draft = UI.with(|cell| {
                            let mut guard = cell.borrow_mut();
                            let s = guard.as_mut()?.settings.as_mut()?;
                            if !s.draft.voice_enabled {
                                s.status_text =
                                    "ボイスをオンにしてからテスト再生してください。".to_owned();
                                return None;
                            }
                            if s.draft.voice_engine == "voicevox"
                                && s.draft.voice_choices.active.is_none()
                            {
                                s.status_text = "先に話者を取得してください。".to_owned();
                                return None;
                            }
                            s.status_text = VOICE_TEST_PENDING.to_owned();
                            Some(s.draft.clone())
                        });
                        redraw_settings();
                        if let Some(prefs) = draft {
                            let id = VOICE_TEST_ID.fetch_add(1, Ordering::AcqRel) + 1;
                            speak_with_feedback(
                                "操舵室アシスタントです。音声テストです。".to_owned(),
                                prefs,
                                Some((hwnd as usize, id)),
                            );
                        }
                    }
                    SettingsAction::LayerFront => {
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                s.draft.window_layer = "front".to_owned();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::LayerNormal => {
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                s.draft.window_layer = "normal".to_owned();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::Save => apply_settings_draft(),
                    SettingsAction::ToggleMaximize => {
                        let area = work_area_rect();
                        let scale = dpi_scale(hwnd);
                        let (nx, ny, nw, nh) = UI.with(|cell| {
                            let mut guard = cell.borrow_mut();
                            let Some(s) = guard.as_mut().and_then(|ui| ui.settings.as_mut()) else {
                                return (
                                    area.left,
                                    area.top,
                                    dip_to_px(520, scale),
                                    dip_to_px(660, scale),
                                );
                            };
                            let aw = area.right - area.left;
                            let ah = area.bottom - area.top;
                            if dip_to_px(s.width, scale) >= aw - 40 {
                                let pw = dip_to_px(520, scale).min(aw);
                                let ph = dip_to_px(660, scale).min(ah);
                                s.width = px_to_dip(pw, scale);
                                s.height = px_to_dip(ph, scale);
                                (area.left + (aw - pw) / 2, area.top + (ah - ph) / 2, pw, ph)
                            } else {
                                s.width = px_to_dip(aw, scale);
                                s.height = px_to_dip(ah, scale);
                                (area.left, area.top, aw, ah)
                            }
                        });
                        unsafe {
                            SetWindowPos(
                                hwnd,
                                null_mut(),
                                nx,
                                ny,
                                nw,
                                nh,
                                SWP_NOZORDER | SWP_NOACTIVATE,
                            );
                        }
                        redraw_settings();
                    }
                    SettingsAction::ToggleEnabled => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.enabled = !s.draft.enabled;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ModeCharacter => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.mode = "character".into();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ModeTray => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.mode = "tray".into();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ThemeSystem => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.appearance = "system".into();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ThemeSoda => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.appearance = "sodashitsu".into();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ColorThemePrev | SettingsAction::ColorThemeNext => {
                        let step: isize = if act == SettingsAction::ColorThemeNext {
                            1
                        } else {
                            -1
                        };
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                let len = COLOR_THEMES.len() as isize;
                                let cur = COLOR_THEMES
                                    .iter()
                                    .position(|(id, _)| *id == s.draft.color_theme)
                                    .unwrap_or(0)
                                    as isize;
                                let next = ((cur + step).rem_euclid(len)) as usize;
                                s.draft.color_theme = COLOR_THEMES[next].0.to_owned();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::SizeDec => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.character_size =
                                    s.draft.character_size.saturating_sub(16).max(64);
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::SizeInc => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.character_size = (s.draft.character_size + 16).min(512);
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ToggleIconRotation => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.icon_rotation = !s.draft.icon_rotation;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ToggleReducedMotion => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.reduced_motion = !s.draft.reduced_motion;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ToggleFollowSystemMotion => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.follow_system_motion = !s.draft.follow_system_motion;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ToggleQuietFullscreen => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.quiet_fullscreen = !s.draft.quiet_fullscreen;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ToggleMute => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.mute = !s.draft.mute;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ToggleRemoteNotifications => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.remote_notifications = !s.draft.remote_notifications;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ResetPosition => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.portrait_pos = None;
                                s.status_text = "保存すると位置を右下へ戻します。".into();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::VoiceCore => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.voice_enabled = true;
                                s.draft.voice_engine = "core".into();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::VoiceStop => {
                        stop_voice_playback();
                        UI.with(|cell| {
                            if let Some(s) = cell
                                .borrow_mut()
                                .as_mut()
                                .and_then(|ui| ui.settings.as_mut())
                            {
                                s.status_text = "読み上げを停止しました。".to_owned();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ToggleVoiceFollowChar => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.voice_follow_character = !s.draft.voice_follow_character;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::TogglePluginChars => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.allow_plugin_characters = !s.draft.allow_plugin_characters;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::TogglePluginViews => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.allow_plugin_views = !s.draft.allow_plugin_views;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::TogglePluginActions => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.allow_plugin_actions = !s.draft.allow_plugin_actions;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ToggleTranscriptionEnabled => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.transcription_enabled = !s.draft.transcription_enabled;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::TranscriptionAgent => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.transcription_provider = "agent".into();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::TranscriptionLocal => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.transcription_provider = "local".into();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::ToggleOcrEnabled => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.ocr_enabled = !s.draft.ocr_enabled;
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::OcrLocal => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.ocr_provider = "local".into();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::OcrAgent => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.ocr_provider = "agent".into();
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::CycleOcrLang => {
                        UI.with(|c| {
                            if let Some(s) =
                                c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                            {
                                s.draft.ocr_language = match s.draft.ocr_language.as_str() {
                                    "jpn+eng" => "jpn".into(),
                                    "jpn" => "eng".into(),
                                    _ => "jpn+eng".into(),
                                };
                            }
                        });
                        redraw_settings();
                    }
                    SettingsAction::PasteServerUrl => {
                        if let Some(clip) = read_clipboard_text() {
                            let trimmed = clip.trim().to_owned();
                            if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                                UI.with(|c| {
                                    if let Some(s) =
                                        c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                                    {
                                        s.draft.server_url = Some(trimmed);
                                        s.status_text =
                                            "URL を反映しました（保存して適用してください）".into();
                                    }
                                });
                            } else {
                                UI.with(|c| {
                                    if let Some(s) =
                                        c.borrow_mut().as_mut().and_then(|u| u.settings.as_mut())
                                    {
                                        s.status_text =
                                            "http:// または https:// の URL をコピーしてください。"
                                                .into();
                                    }
                                });
                            }
                            redraw_settings();
                        }
                    }
                    SettingsAction::OpenBrowser => {
                        let url = UI
                            .with(|c| c.borrow().as_ref().and_then(|u| u.prefs.server_url.clone()));
                        if let Some(url) = url {
                            open_sodashitsu_webview_or_browser(&url);
                        }
                    }
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as i32;
            UI.with(|cell| {
                if let Some(s) = cell
                    .borrow_mut()
                    .as_mut()
                    .and_then(|ui| ui.settings.as_mut())
                {
                    s.scroll_y = (s.scroll_y - delta / 3).clamp(0, s.max_scroll);
                }
            });
            redraw_settings();
            0
        }
        WM_CAPTURECHANGED => {
            UI.with(|cell| {
                if let Some(s) = cell
                    .borrow_mut()
                    .as_mut()
                    .and_then(|ui| ui.settings.as_mut())
                {
                    s.dragging = false;
                    s.resizing = None;
                }
            });
            0
        }
        WM_CLOSE => unsafe {
            DestroyWindow(hwnd);
            0
        },
        WM_DESTROY => {
            let standalone = UI.with(|cell| {
                if let Some(ui) = cell.borrow_mut().as_mut() {
                    ui.settings = None;
                    ui.portrait_hwnd.is_null()
                } else {
                    false
                }
            });
            if standalone {
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::PostQuitMessage(0);
                }
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

// ============================================================================
// Tools Window (Frameless Transparent Gold-Bordered Card)
// ============================================================================

pub fn open_tools_window() {
    let existing = UI.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|ui| ui.tools.as_ref())
            .map(|t| t.hwnd)
    });
    if let Some(hwnd) = existing
        && unsafe { IsWindow(hwnd) != 0 }
    {
        redraw_tools();
        unsafe {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
        return;
    }

    let portrait_hwnd = UI.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|g| g.as_ref().map(|ui| ui.portrait_hwnd))
            .unwrap_or(null_mut())
    });
    let scale = dpi_scale(portrait_hwnd);
    let area = work_area_rect_for(portrait_hwnd);
    let pw = dip_to_px(640, scale).min(area.right - area.left);
    let ph = dip_to_px(680, scale).min(area.bottom - area.top);
    let x = area.left + ((area.right - area.left) - pw) / 2;
    let y = area.top + ((area.bottom - area.top) - ph) / 2;
    let hinstance = unsafe { GetModuleHandleW(null()) };
    let class_w = wide(CLASS_TOOLS);
    let mut wc: WNDCLASSW = unsafe { zeroed() };
    wc.lpfnWndProc = Some(tools_wnd_proc);
    wc.hInstance = hinstance;
    wc.hCursor = unsafe { LoadCursorW(null_mut(), IDC_ARROW) };
    wc.lpszClassName = class_w.as_ptr();
    unsafe { RegisterClassW(&wc) };

    let title_w = wide("操舵室 ツール");
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            class_w.as_ptr(),
            title_w.as_ptr(),
            WS_POPUP,
            x,
            y,
            pw,
            ph,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        )
    };
    if hwnd.is_null() {
        return;
    }
    apply_sodashitsu_window_icon(hwnd);
    let w = px_to_dip(pw, dpi_scale(hwnd)).max(320);
    let h = px_to_dip(ph, dpi_scale(hwnd)).max(260);
    UI.with(|cell| {
        if let Some(ui) = cell.borrow_mut().as_mut() {
            ui.tools = Some(ToolsState {
                hwnd,
                width: w,
                height: h,
                scroll_y: 0,
                max_scroll: 0,
                scrollbar_track: None,
                scrollbar_dragging: false,
                working_text: String::new(),
                status_text: "文章・録音・スクショ・OCR・リマインダーを利用できます。".to_owned(),
                hits: Vec::new(),
                hover: None,
                dragging: false,
                drag_start_cursor: POINT { x: 0, y: 0 },
                drag_start_win: POINT { x: 0, y: 0 },
                resizing: None,
                resize_start_rect: RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
            });
        }
    });
    redraw_tools();
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
    }
}

fn redraw_tools() {
    UI.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(ui) = guard.as_mut() else {
            return;
        };
        let theme = Theme::for_prefs(&ui.prefs);
        let Some(t) = ui.tools.as_mut() else {
            return;
        };
        let w = t.width;
        let h = t.height;
        let mut canvas = Canvas::new(w, h);
        let mut texts: Vec<TextDraw> = Vec::new();
        t.hits.clear();

        canvas.fill_rounded_rect(6, 7, w - 8, h - 8, 20.0, [0x00, 0x00, 0x00, 0x66]);
        canvas.fill_rounded_rect(4, 4, w - 8, h - 8, 20.0, theme.bg);
        canvas.stroke_rounded_rect(4, 4, w - 8, h - 8, 20.0, 2.0, theme.gold);

        let icon_rgba = render_sodashitsu_icon_rgba(22, 0.0);
        canvas.blit_rgba(18, 17, 22, 22, &icon_rgba);
        texts.push(TextDraw {
            text: "アシスタントのツール".to_owned(),
            rect: HitRect {
                x: 46,
                y: 16,
                w: w - 160,
                h: 26,
            },
            color: theme.fg,
            font_size: 16,
            bold: true,
            flags: DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        });
        let close_rc = HitRect {
            x: w - 44,
            y: 14,
            w: 28,
            h: 26,
        };
        let max_rc = HitRect {
            x: close_rc.x - 32,
            y: 14,
            w: 28,
            h: 26,
        };
        let min_rc = HitRect {
            x: max_rc.x - 32,
            y: 14,
            w: 28,
            h: 26,
        };
        if t.hover == Some(ToolsAction::Minimize) {
            canvas.fill_rounded_rect(min_rc.x, min_rc.y, min_rc.w, min_rc.h, 6.0, theme.surface);
        }
        if t.hover == Some(ToolsAction::ToggleMaximize) {
            canvas.fill_rounded_rect(max_rc.x, max_rc.y, max_rc.w, max_rc.h, 6.0, theme.surface);
        }
        if t.hover == Some(ToolsAction::Close) {
            canvas.fill_rounded_rect(
                close_rc.x,
                close_rc.y,
                close_rc.w,
                close_rc.h,
                6.0,
                theme.close_hover,
            );
        }
        texts.push(TextDraw {
            text: "−".to_owned(),
            rect: min_rc,
            color: theme.fg,
            font_size: 15,
            bold: false,
            flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        });
        texts.push(TextDraw {
            text: "□".to_owned(),
            rect: max_rc,
            color: theme.fg,
            font_size: 14,
            bold: false,
            flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        });
        texts.push(TextDraw {
            text: "✕".to_owned(),
            rect: close_rc,
            color: theme.fg,
            font_size: 14,
            bold: false,
            flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        });
        t.hits.push((min_rc, ToolsAction::Minimize));
        t.hits.push((max_rc, ToolsAction::ToggleMaximize));
        t.hits.push((close_rc, ToolsAction::Close));

        let inner_x = 20;
        let inner_w = w - 48;
        let is_recording = RECORD_CTRL.lock().ok().is_some_and(|g| g.is_some());
        if let Ok(mut st) = LAST_RECORD_STATUS.lock()
            && let Some(msg) = st.take()
        {
            t.status_text = msg;
        }
        let rec_banner_h = if is_recording { 32 } else { 0 };
        if is_recording {
            let brc = HitRect {
                x: inner_x,
                y: 50,
                w: inner_w,
                h: 26,
            };
            canvas.fill_rounded_rect(brc.x, brc.y, brc.w, brc.h, 6.0, theme.close_hover);
            texts.push(TextDraw {
                text: "● マイクを録音しています（クリックで停止）".to_owned(),
                rect: brc,
                color: [0xFF, 0xFF, 0xFF, 0xFF],
                font_size: 12,
                bold: true,
                flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            });
            t.hits.push((brc, ToolsAction::ToggleRecord));
        }
        let content_top = 56 + rec_banner_h;
        let footer_y = h - 20;
        let content_h = (footer_y - content_top).max(120);
        let mut cy = content_top - t.scroll_y;
        let start_y = cy;

        let draw_btn = |canvas: &mut Canvas,
                        texts: &mut Vec<TextDraw>,
                        hits: &mut Vec<(HitRect, ToolsAction)>,
                        rc: HitRect,
                        label: &str,
                        act: ToolsAction,
                        accent: bool| {
            let bg = if accent {
                if t.hover == Some(act) {
                    theme.gold
                } else {
                    theme.button_bg
                }
            } else if t.hover == Some(act) {
                theme.strong_surface
            } else {
                theme.surface
            };
            let fg = if accent { theme.button_fg } else { theme.fg };
            canvas.fill_rounded_rect(rc.x, rc.y, rc.w, rc.h, 8.0, bg);
            texts.push(TextDraw {
                text: label.to_owned(),
                rect: rc,
                color: fg,
                font_size: 12,
                bold: accent,
                flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            });
            if rc.y + rc.h > content_top && rc.y < footer_y {
                hits.push((rc, act));
            }
        };

        // 1. クイックナビゲーション
        let nav_h = 74;
        if cy + nav_h > content_top && cy < footer_y {
            canvas.fill_rounded_rect(inner_x, cy, inner_w, nav_h, 10.0, theme.muted_surface);
            canvas.stroke_rounded_rect(inner_x, cy, inner_w, nav_h, 10.0, 1.0, theme.line);
            texts.push(TextDraw {
                text: "クイック移動".to_owned(),
                rect: HitRect {
                    x: inner_x + 12,
                    y: cy + 8,
                    w: inner_w - 24,
                    h: 20,
                },
                color: theme.gold,
                font_size: 13,
                bold: true,
                flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
            });
            let mut bx = inner_x + 12;
            for (lbl, act, bw, acc) in [
                ("会話を開く", ToolsAction::OpenBubble, 100, true),
                ("設定を開く", ToolsAction::OpenSettings, 100, false),
                (
                    "操舵室をブラウザで開く",
                    ToolsAction::OpenBrowser,
                    166,
                    false,
                ),
                ("更新", ToolsAction::RefreshLive, 64, false),
            ] {
                draw_btn(
                    &mut canvas,
                    &mut texts,
                    &mut t.hits,
                    HitRect {
                        x: bx,
                        y: cy + 32,
                        w: bw,
                        h: 32,
                    },
                    lbl,
                    act,
                    acc,
                );
                bx += bw + 8;
            }
        }
        cy += nav_h + 10;

        // 2. 文章・メモ（クリップボード・要約・翻訳・読上げ）
        let txt_h = 114;
        if cy + txt_h > content_top && cy < footer_y {
            canvas.fill_rounded_rect(inner_x, cy, inner_w, txt_h, 10.0, theme.muted_surface);
            canvas.stroke_rounded_rect(inner_x, cy, inner_w, txt_h, 10.0, 1.0, theme.line);
            texts.push(TextDraw {
                text: "文章・メモ（クリップボード連携・要約・翻訳・読上げ）".to_owned(),
                rect: HitRect {
                    x: inner_x + 12,
                    y: cy + 8,
                    w: inner_w - 24,
                    h: 20,
                },
                color: theme.gold,
                font_size: 13,
                bold: true,
                flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
            });
            let mut bx = inner_x + 12;
            for (lbl, act, bw, acc) in [
                ("コピー文章を読込", ToolsAction::LoadClipboard, 126, false),
                ("要約文面→会話", ToolsAction::SummarizeToChat, 114, true),
                ("英語翻訳→会話", ToolsAction::TranslateEnToChat, 114, false),
                ("日本語訳→会話", ToolsAction::TranslateJaToChat, 114, false),
            ] {
                draw_btn(
                    &mut canvas,
                    &mut texts,
                    &mut t.hits,
                    HitRect {
                        x: bx,
                        y: cy + 32,
                        w: bw,
                        h: 32,
                    },
                    lbl,
                    act,
                    acc,
                );
                bx += bw + 8;
            }
            bx = inner_x + 12;
            for (lbl, act, bw, acc) in [
                ("メモ帳を開く", ToolsAction::OpenNotes, 110, false),
                ("文章を読み上げ", ToolsAction::SpeakClipboard, 120, false),
                ("読み上げ停止", ToolsAction::StopVoice, 106, false),
            ] {
                draw_btn(
                    &mut canvas,
                    &mut texts,
                    &mut t.hits,
                    HitRect {
                        x: bx,
                        y: cy + 72,
                        w: bw,
                        h: 30,
                    },
                    lbl,
                    act,
                    acc,
                );
                bx += bw + 8;
            }
        }
        cy += txt_h + 10;

        // 3. 録音・スクショ・OCR
        let cap_h = 74;
        if cy + cap_h > content_top && cy < footer_y {
            canvas.fill_rounded_rect(inner_x, cy, inner_w, cap_h, 10.0, theme.muted_surface);
            canvas.stroke_rounded_rect(inner_x, cy, inner_w, cap_h, 10.0, 1.0, theme.line);
            texts.push(TextDraw {
                text: "音声録音・スクリーンショット・画像OCR".to_owned(),
                rect: HitRect {
                    x: inner_x + 12,
                    y: cy + 8,
                    w: inner_w - 24,
                    h: 20,
                },
                color: theme.gold,
                font_size: 13,
                bold: true,
                flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
            });
            let mut bx = inner_x + 12;
            for (lbl, act, bw, acc) in [
                (
                    if is_recording {
                        "■ 録音停止"
                    } else {
                        "● 音声録音"
                    },
                    ToolsAction::ToggleRecord,
                    104,
                    true,
                ),
                ("スクショ撮影", ToolsAction::CaptureScreen, 104, false),
                ("画面OCR実行", ToolsAction::CaptureOcr, 104, true),
                ("OCR結果→会話", ToolsAction::OcrToChat, 118, false),
            ] {
                draw_btn(
                    &mut canvas,
                    &mut texts,
                    &mut t.hits,
                    HitRect {
                        x: bx,
                        y: cy + 32,
                        w: bw,
                        h: 32,
                    },
                    lbl,
                    act,
                    acc,
                );
                bx += bw + 8;
            }
        }
        cy += cap_h + 10;

        // 4. リマインダー管理
        let live_snap = LIVE_SNAPSHOT
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .unwrap_or_default();
        let rem_rows = live_snap.reminders.len().min(4);
        let rem_h = 78
            + if rem_rows > 0 {
                rem_rows as i32 * 28 + 8
            } else {
                24
            };
        if cy + rem_h > content_top && cy < footer_y {
            canvas.fill_rounded_rect(inner_x, cy, inner_w, rem_h, 10.0, theme.muted_surface);
            canvas.stroke_rounded_rect(inner_x, cy, inner_w, rem_h, 10.0, 1.0, theme.line);
            texts.push(TextDraw {
                text: format!("リマインダー（予定 {}件）", live_snap.reminders.len()),
                rect: HitRect {
                    x: inner_x + 12,
                    y: cy + 8,
                    w: inner_w - 24,
                    h: 20,
                },
                color: theme.gold,
                font_size: 13,
                bold: true,
                flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
            });
            let mut bx = inner_x + 12;
            for (lbl, mins, bw) in [
                ("5分後", 5u64, 84),
                ("15分後", 15, 84),
                ("30分後", 30, 84),
                ("60分後", 60, 84),
            ] {
                draw_btn(
                    &mut canvas,
                    &mut texts,
                    &mut t.hits,
                    HitRect {
                        x: bx,
                        y: cy + 32,
                        w: bw,
                        h: 30,
                    },
                    lbl,
                    ToolsAction::AddReminderMins(mins),
                    false,
                );
                bx += bw + 8;
            }
            if rem_rows == 0 {
                texts.push(TextDraw {
                    text: "登録中のリマインダーはありません。".to_owned(),
                    rect: HitRect {
                        x: inner_x + 12,
                        y: cy + 70,
                        w: inner_w - 24,
                        h: 20,
                    },
                    color: theme.border,
                    font_size: 12,
                    bold: false,
                    flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
                });
            } else {
                for (i, r) in live_snap.reminders.iter().take(rem_rows).enumerate() {
                    let ry = cy + 70 + i as i32 * 28;
                    texts.push(TextDraw {
                        text: format!(
                            "{} {} - {}",
                            if r.fired { "🔔" } else { "⏰" },
                            r.title,
                            r.message
                        ),
                        rect: HitRect {
                            x: inner_x + 12,
                            y: ry,
                            w: inner_w - 86,
                            h: 24,
                        },
                        color: theme.fg,
                        font_size: 12,
                        bold: false,
                        flags: DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                    });
                    draw_btn(
                        &mut canvas,
                        &mut texts,
                        &mut t.hits,
                        HitRect {
                            x: inner_x + inner_w - 66,
                            y: ry + 1,
                            w: 54,
                            h: 22,
                        },
                        "確認",
                        ToolsAction::AckReminder(i),
                        true,
                    );
                }
            }
        }
        cy += rem_h + 10;

        // 5. ステータス・直近結果
        let st_h = 120;
        if cy + st_h > content_top && cy < footer_y {
            canvas.fill_rounded_rect(inner_x, cy, inner_w, st_h, 10.0, theme.muted_surface);
            canvas.stroke_rounded_rect(inner_x, cy, inner_w, st_h, 10.0, 1.0, theme.line);
            texts.push(TextDraw {
                text: "実行結果・作業テキスト".to_owned(),
                rect: HitRect {
                    x: inner_x + 12,
                    y: cy + 8,
                    w: inner_w - 24,
                    h: 20,
                },
                color: theme.gold,
                font_size: 13,
                bold: true,
                flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
            });
            texts.push(TextDraw {
                text: t.status_text.clone(),
                rect: HitRect {
                    x: inner_x + 12,
                    y: cy + 32,
                    w: inner_w - 24,
                    h: st_h - 40,
                },
                color: theme.fg,
                font_size: 12,
                bold: false,
                flags: DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX,
            });
        }
        cy += st_h + 10;

        texts.retain(|td| {
            let in_header = td.rect.y + td.rect.h <= content_top;
            let in_viewport = td.rect.y >= content_top - 2 && td.rect.y + td.rect.h <= footer_y + 2;
            in_header || in_viewport
        });

        let total_h = cy - start_y;
        t.max_scroll = (total_h - content_h).max(0);
        t.scroll_y = t.scroll_y.clamp(0, t.max_scroll);

        // Mask header over scrolled content
        canvas.fill_rounded_rect(6, 6, w - 12, content_top - 8, 18.0, theme.bg);
        canvas.blit_rgba(18, 17, 22, 22, &icon_rgba);
        // Scrollbar
        let sb_x = w - 18;
        canvas.fill_rounded_rect(sb_x, content_top, 6, content_h, 3.0, theme.input);
        if t.max_scroll > 0 {
            let ratio = content_h as f32 / total_h.max(1) as f32;
            let thumb_h = ((content_h as f32 * ratio).round() as i32).clamp(28, content_h);
            let thumb_y = content_top
                + ((content_h - thumb_h) as f32 * (t.scroll_y as f32 / t.max_scroll as f32)).round()
                    as i32;
            canvas.fill_rounded_rect(sb_x, thumb_y, 6, thumb_h, 3.0, theme.button_bg);
            t.scrollbar_track = Some((
                HitRect {
                    x: sb_x - 4,
                    y: content_top,
                    w: 14,
                    h: content_h,
                },
                thumb_h,
            ));
        } else {
            t.scrollbar_track = None;
        }
        canvas.stroke_rounded_rect(4, 4, w - 8, h - 8, 20.0, 2.0, theme.gold);

        unsafe { present_layered(t.hwnd, &canvas, &texts, None) };
    });
}

unsafe extern "system" fn tools_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            let scale = dpi_scale(hwnd);
            let y = px_to_dip(((lparam >> 16) & 0xFFFF) as i16 as i32, scale);
            let x = px_to_dip((lparam & 0xFFFF) as i16 as i32, scale);
            let started_scroll = UI.with(|cell| {
                let mut guard = cell.borrow_mut();
                let Some(t) = guard.as_mut().and_then(|ui| ui.tools.as_mut()) else {
                    return false;
                };
                if t.max_scroll > 0
                    && let Some((track, thumb_h)) = t.scrollbar_track
                    && track.contains(x, y)
                {
                    t.scrollbar_dragging = true;
                    t.scroll_y = scroll_y_from_pointer(y, track, thumb_h, t.max_scroll);
                    return true;
                }
                false
            });
            if started_scroll {
                unsafe { SetCapture(hwnd) };
                redraw_tools();
                return 0;
            }
            let (resize_edge, is_hit) = UI.with(|cell| {
                let guard = cell.borrow();
                let Some(t) = guard.as_ref().and_then(|ui| ui.tools.as_ref()) else {
                    return (None, false);
                };
                let edge = hit_window_resize(x, y, t.width, t.height);
                let hit = t.hits.iter().any(|(rc, _)| rc.contains(x, y));
                (edge, hit)
            });
            if let Some(edge) = resize_edge {
                let mut cursor: POINT = unsafe { zeroed() };
                let mut wr: RECT = unsafe { zeroed() };
                unsafe {
                    GetCursorPos(&mut cursor);
                    GetWindowRect(hwnd, &mut wr);
                    SetCapture(hwnd);
                }
                UI.with(|cell| {
                    if let Some(t) = cell.borrow_mut().as_mut().and_then(|ui| ui.tools.as_mut()) {
                        t.resizing = Some(edge);
                        t.drag_start_cursor = cursor;
                        t.resize_start_rect = wr;
                    }
                });
            } else if !is_hit && y <= 50 {
                let mut cursor: POINT = unsafe { zeroed() };
                let mut wr: RECT = unsafe { zeroed() };
                unsafe {
                    GetCursorPos(&mut cursor);
                    GetWindowRect(hwnd, &mut wr);
                    SetCapture(hwnd);
                }
                UI.with(|cell| {
                    if let Some(t) = cell.borrow_mut().as_mut().and_then(|ui| ui.tools.as_mut()) {
                        t.dragging = true;
                        t.drag_start_cursor = cursor;
                        t.drag_start_win = POINT {
                            x: wr.left,
                            y: wr.top,
                        };
                    }
                });
            }
            0
        }
        WM_MOUSEMOVE => {
            let scale = dpi_scale(hwnd);
            let y_dip = px_to_dip(((lparam >> 16) & 0xFFFF) as i16 as i32, scale);
            let scrolled = UI.with(|cell| {
                let mut guard = cell.borrow_mut();
                let Some(t) = guard.as_mut().and_then(|ui| ui.tools.as_mut()) else {
                    return false;
                };
                if t.scrollbar_dragging
                    && let Some((track, thumb_h)) = t.scrollbar_track
                {
                    t.scroll_y = scroll_y_from_pointer(y_dip, track, thumb_h, t.max_scroll);
                    return true;
                }
                false
            });
            if scrolled {
                redraw_tools();
                return 0;
            }
            let resized = UI.with(|cell| {
                let mut guard = cell.borrow_mut();
                let t = guard.as_mut()?.tools.as_mut()?;
                let edge = t.resizing?;
                let mut cursor: POINT = unsafe { zeroed() };
                unsafe { GetCursorPos(&mut cursor) };
                let next = compute_resized_rect(
                    t.resize_start_rect,
                    edge,
                    cursor.x - t.drag_start_cursor.x,
                    cursor.y - t.drag_start_cursor.y,
                    dip_to_px(360, scale),
                    dip_to_px(300, scale),
                );
                let nw = next.right - next.left;
                let nh = next.bottom - next.top;
                t.width = px_to_dip(nw, scale).max(300);
                t.height = px_to_dip(nh, scale).max(240);
                Some((next.left, next.top, nw, nh))
            });
            if let Some((nx, ny, nw, nh)) = resized {
                unsafe {
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        nx,
                        ny,
                        nw,
                        nh,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                redraw_tools();
                return 0;
            }
            let move_pos = UI.with(|cell| {
                let guard = cell.borrow();
                let t = guard.as_ref()?.tools.as_ref()?;
                if !t.dragging {
                    return None;
                }
                let mut cursor: POINT = unsafe { zeroed() };
                unsafe { GetCursorPos(&mut cursor) };
                Some((
                    t.drag_start_win.x + (cursor.x - t.drag_start_cursor.x),
                    t.drag_start_win.y + (cursor.y - t.drag_start_cursor.y),
                ))
            });
            if let Some((nx, ny)) = move_pos {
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
                return 0;
            }
            let x = px_to_dip((lparam & 0xFFFF) as i16 as i32, scale);
            let y = px_to_dip(((lparam >> 16) & 0xFFFF) as i16 as i32, scale);
            let (changed, over_btn, edge) = UI.with(|cell| {
                let mut guard = cell.borrow_mut();
                let Some(t) = guard.as_mut().and_then(|ui| ui.tools.as_mut()) else {
                    return (false, false, None);
                };
                let edge = hit_window_resize(x, y, t.width, t.height);
                let next = if edge.is_some() {
                    None
                } else {
                    t.hits
                        .iter()
                        .rev()
                        .find(|(rc, _)| rc.contains(x, y))
                        .map(|(_, a)| *a)
                };
                let changed = next != t.hover;
                t.hover = next;
                (changed, next.is_some(), edge)
            });
            unsafe {
                let cur = if let Some(e) = edge {
                    cursor_for_resize(e)
                } else if over_btn {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                SetCursor(LoadCursorW(null_mut(), cur));
            }
            if changed {
                redraw_tools();
            }
            0
        }
        WM_LBUTTONUP => {
            let was_dragging = UI.with(|cell| {
                let mut guard = cell.borrow_mut();
                if let Some(t) = guard.as_mut().and_then(|ui| ui.tools.as_mut()) {
                    let d = t.dragging || t.scrollbar_dragging || t.resizing.take().is_some();
                    t.dragging = false;
                    t.scrollbar_dragging = false;
                    d
                } else {
                    false
                }
            });
            if was_dragging {
                unsafe { ReleaseCapture() };
                return 0;
            }
            let scale = dpi_scale(hwnd);
            let x = px_to_dip((lparam & 0xFFFF) as i16 as i32, scale);
            let y = px_to_dip(((lparam >> 16) & 0xFFFF) as i16 as i32, scale);
            let action = UI.with(|cell| {
                let guard = cell.borrow();
                let t = guard.as_ref()?.tools.as_ref()?;
                t.hits
                    .iter()
                    .rev()
                    .find(|(rc, _)| rc.contains(x, y))
                    .map(|(_, a)| *a)
            });
            if let Some(act) = action {
                match act {
                    ToolsAction::Close => unsafe {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    },
                    ToolsAction::Minimize => unsafe {
                        ShowWindow(hwnd, SW_MINIMIZE);
                    },
                    ToolsAction::ToggleMaximize => {
                        let area = work_area_rect();
                        let scale = dpi_scale(hwnd);
                        let (nx, ny, nw, nh) = UI.with(|cell| {
                            let mut guard = cell.borrow_mut();
                            let Some(t) = guard.as_mut().and_then(|ui| ui.tools.as_mut()) else {
                                return (
                                    area.left,
                                    area.top,
                                    dip_to_px(640, scale),
                                    dip_to_px(680, scale),
                                );
                            };
                            let aw = area.right - area.left;
                            let ah = area.bottom - area.top;
                            if dip_to_px(t.width, scale) >= aw - 40 {
                                let pw = dip_to_px(640, scale).min(aw);
                                let ph = dip_to_px(680, scale).min(ah);
                                t.width = px_to_dip(pw, scale);
                                t.height = px_to_dip(ph, scale);
                                (area.left + (aw - pw) / 2, area.top + (ah - ph) / 2, pw, ph)
                            } else {
                                t.width = px_to_dip(aw, scale);
                                t.height = px_to_dip(ah, scale);
                                (area.left, area.top, aw, ah)
                            }
                        });
                        unsafe {
                            SetWindowPos(
                                hwnd,
                                null_mut(),
                                nx,
                                ny,
                                nw,
                                nh,
                                SWP_NOZORDER | SWP_NOACTIVATE,
                            );
                        }
                        redraw_tools();
                    }
                    ToolsAction::LoadClipboard => {
                        let txt = read_clipboard_text().unwrap_or_default();
                        UI.with(|c| {
                            if let Some(t) = c.borrow_mut().as_mut().and_then(|u| u.tools.as_mut())
                            {
                                if txt.is_empty() {
                                    t.status_text = "クリップボードにテキストがありません。".into();
                                } else {
                                    t.working_text = txt.clone();
                                    let preview: String = txt.chars().take(160).collect();
                                    t.status_text = format!("読込済み: {preview}");
                                }
                            }
                        });
                        redraw_tools();
                    }
                    ToolsAction::SummarizeToChat => {
                        let src = UI.with(|c| {
                            c.borrow()
                                .as_ref()
                                .and_then(|u| u.tools.as_ref())
                                .map(|t| t.working_text.clone())
                                .unwrap_or_default()
                        });
                        let body = if src.is_empty() {
                            read_clipboard_text().unwrap_or_default()
                        } else {
                            src
                        };
                        if !body.is_empty() {
                            send_draft_to_bubble(&format!(
                                "以下の文章を簡潔に要約してください:\n\n{body}"
                            ));
                        }
                    }
                    ToolsAction::TranslateEnToChat => {
                        let src = UI.with(|c| {
                            c.borrow()
                                .as_ref()
                                .and_then(|u| u.tools.as_ref())
                                .map(|t| t.working_text.clone())
                                .unwrap_or_default()
                        });
                        let body = if src.is_empty() {
                            read_clipboard_text().unwrap_or_default()
                        } else {
                            src
                        };
                        if !body.is_empty() {
                            send_draft_to_bubble(&format!(
                                "以下の文章を自然な英語に翻訳してください:\n\n{body}"
                            ));
                        }
                    }
                    ToolsAction::TranslateJaToChat => {
                        let src = UI.with(|c| {
                            c.borrow()
                                .as_ref()
                                .and_then(|u| u.tools.as_ref())
                                .map(|t| t.working_text.clone())
                                .unwrap_or_default()
                        });
                        let body = if src.is_empty() {
                            read_clipboard_text().unwrap_or_default()
                        } else {
                            src
                        };
                        if !body.is_empty() {
                            send_draft_to_bubble(&format!(
                                "以下の文章を自然な日本語に翻訳してください:\n\n{body}"
                            ));
                        }
                    }
                    ToolsAction::SpeakClipboard => {
                        let (src, prefs) = UI.with(|c| {
                            let g = c.borrow();
                            let txt = g
                                .as_ref()
                                .and_then(|u| u.tools.as_ref())
                                .map(|t| t.working_text.clone())
                                .unwrap_or_default();
                            let p = g.as_ref().map(|u| u.prefs.clone()).unwrap_or_default();
                            (txt, p)
                        });
                        let body = if src.is_empty() {
                            read_clipboard_text().unwrap_or_default()
                        } else {
                            src
                        };
                        if !body.is_empty() {
                            let mut p = prefs;
                            p.voice_enabled = true;
                            speak_text_async(body, p);
                        }
                    }
                    ToolsAction::StopVoice => {
                        stop_voice_playback();
                    }
                    ToolsAction::OcrToChat => {
                        let body = read_clipboard_text().unwrap_or_default();
                        if !body.is_empty() {
                            send_draft_to_bubble(&body);
                        }
                    }
                    ToolsAction::AckReminder(idx) => {
                        let rem_id = LIVE_SNAPSHOT
                            .lock()
                            .ok()
                            .and_then(|g| {
                                g.as_ref()
                                    .and_then(|s| s.reminders.get(idx).map(|r| r.id.clone()))
                            })
                            .unwrap_or_default();
                        let url = UI
                            .with(|c| c.borrow().as_ref().and_then(|u| u.prefs.server_url.clone()));
                        if !rem_id.is_empty()
                            && let Some(url) = url
                            && let Ok(session) = std::env::var("SODA_SESSION")
                        {
                            std::thread::spawn(move || {
                                let _ = http_post_loopback_json(
                                    &url,
                                    &session,
                                    "/api/v1/assistant/reminders/ack",
                                    &serde_json::json!({ "id": rem_id }),
                                );
                                trigger_live_sync_async();
                            });
                        }
                    }
                    ToolsAction::OpenBubble => open_bubble_window(),
                    ToolsAction::OpenSettings => open_settings_window(),
                    ToolsAction::OpenBrowser => {
                        let url = UI.with(|cell| {
                            cell.borrow()
                                .as_ref()
                                .and_then(|ui| ui.prefs.server_url.clone())
                        });
                        if let Some(url) = url {
                            open_sodashitsu_webview_or_browser(&url);
                        }
                    }
                    ToolsAction::ToggleRecord => {
                        let msg = toggle_audio_recording();
                        UI.with(|cell| {
                            if let Some(t) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.tools.as_mut())
                            {
                                t.status_text = msg;
                            }
                        });
                        redraw_tools();
                    }
                    ToolsAction::CaptureScreen => {
                        let msg = match capture_primary_screen_png() {
                            Ok(path) => {
                                format!("スクリーンショットを保存しました: {}", path.display())
                            }
                            Err(e) => e,
                        };
                        UI.with(|cell| {
                            if let Some(t) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.tools.as_mut())
                            {
                                t.status_text = msg;
                            }
                        });
                        redraw_tools();
                    }
                    ToolsAction::CaptureOcr => {
                        let portrait_raw = UI.with(|cell| {
                            cell.borrow()
                                .as_ref()
                                .map(|ui| ui.portrait_hwnd as usize)
                                .unwrap_or(0)
                        });
                        let msg = match capture_primary_screen_png() {
                            Ok(path) => {
                                let p_str = path.to_string_lossy().replace('\'', "''");
                                let ps = format!(
                                    "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
                                     Add-Type -AssemblyName System.Runtime.WindowsRuntime; \
                                     $asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }})[0]; \
                                     function Await($op, $t) {{ $m = $asTask.MakeGenericMethod($t); $task = $m.Invoke($null, @($op)); $task.Wait(-1) | Out-Null; $task.Result }}; \
                                     [Windows.Media.Ocr.OcrEngine,Windows.Foundation,ContentType=WindowsRuntime]|Out-Null; \
                                     [Windows.Graphics.Imaging.BitmapDecoder,Windows.Foundation,ContentType=WindowsRuntime]|Out-Null; \
                                     [Windows.Storage.StorageFile,Windows.Foundation,ContentType=WindowsRuntime]|Out-Null; \
                                     $f = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync('{p_str}')) ([Windows.Storage.StorageFile]); \
                                     $s = Await ($f.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream]); \
                                     $d = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($s)) ([Windows.Graphics.Imaging.BitmapDecoder]); \
                                     $b = Await ($d.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap]); \
                                     $e = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages(); \
                                     $r = Await ($e.RecognizeAsync($b)) ([Windows.Media.Ocr.OcrResult]); \
                                     if ($r.Text) {{ Set-Clipboard -Value $r.Text }}; \
                                     $r.Text"
                                );
                                std::thread::spawn(move || {
                                    use std::os::windows::process::CommandExt as _;
                                    let res = std::process::Command::new("powershell.exe")
                                        .env_remove("SODA_AIV_TOKEN")
                                        .creation_flags(0x0800_0000)
                                        .args([
                                            "-NoProfile",
                                            "-WindowStyle",
                                            "Hidden",
                                            "-Command",
                                            &ps,
                                        ])
                                        .output();
                                    let status = match res {
                                        Ok(out) if out.status.success() => {
                                            let txt = String::from_utf8_lossy(&out.stdout)
                                                .trim()
                                                .to_owned();
                                            if txt.is_empty() {
                                                "OCR: テキストが検出されませんでした".to_owned()
                                            } else {
                                                append_clipboard_history(&txt);
                                                let preview: String =
                                                    txt.chars().take(120).collect();
                                                format!("OCR 結果 (コピー済): {preview}")
                                            }
                                        }
                                        _ => format!(
                                            "OCR 実行不可（画像は保存済み: {}）",
                                            path.display()
                                        ),
                                    };
                                    if let Ok(mut st) = LAST_RECORD_STATUS.lock() {
                                        *st = Some(status);
                                    }
                                    if portrait_raw != 0 {
                                        unsafe {
                                            PostMessageW(portrait_raw as HWND, WM_LIVE_SYNC, 0, 0);
                                        }
                                    }
                                });
                                "画面を撮影し、Windows OCR を実行しています...".to_owned()
                            }
                            Err(e) => e,
                        };
                        UI.with(|cell| {
                            if let Some(t) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.tools.as_mut())
                            {
                                t.status_text = msg;
                            }
                        });
                        redraw_tools();
                    }
                    ToolsAction::OpenNotes => {
                        let notes_path = app_data_dir().join("notes.txt");
                        if !notes_path.exists() {
                            let _ = fs::write(&notes_path, "# 操舵室 クイックメモ\r\n");
                        }
                        open_in_app_notes_window(&notes_path);
                        UI.with(|cell| {
                            if let Some(t) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.tools.as_mut())
                            {
                                t.status_text =
                                    format!("アプリ内メモを開きました: {}", notes_path.display());
                            }
                        });
                        redraw_tools();
                    }
                    ToolsAction::AddReminderMins(mins) => {
                        let server_url = UI.with(|cell| {
                            cell.borrow()
                                .as_ref()
                                .and_then(|ui| ui.prefs.server_url.clone())
                        });
                        let label = format!("{mins}分リマインダー");
                        let text = format!("{mins}分が経過しました。");
                        let secs = mins * 60;
                        if let (Some(url), Ok(session)) =
                            (server_url, std::env::var("SODA_SESSION"))
                        {
                            let due_at_ms = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_millis() as u64 + secs * 1000)
                                .unwrap_or(secs * 1000);
                            let label_c = label.clone();
                            let text_c = text.clone();
                            std::thread::spawn(move || {
                                let ok = http_post_loopback_json(
                                    &url,
                                    &session,
                                    "/api/v1/assistant/reminders",
                                    &serde_json::json!({
                                        "title": label_c,
                                        "message": text_c,
                                        "dueAtMs": due_at_ms
                                    }),
                                )
                                .is_some();
                                if !ok && let Ok(mut list) = LOCAL_REMINDERS.lock() {
                                    list.push((
                                        std::time::Instant::now()
                                            + std::time::Duration::from_secs(secs),
                                        text_c,
                                    ));
                                }
                            });
                            trigger_live_sync_async();
                        } else if let Ok(mut list) = LOCAL_REMINDERS.lock() {
                            list.push((
                                std::time::Instant::now() + std::time::Duration::from_secs(secs),
                                text,
                            ));
                        }
                        UI.with(|cell| {
                            if let Some(t) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.tools.as_mut())
                            {
                                t.status_text = format!(
                                    "{mins}分後のリマインダーを登録しました（サーバー同期＋通知＋音声）。"
                                );
                            }
                        });
                        redraw_tools();
                    }
                    ToolsAction::RefreshLive => {
                        trigger_live_sync_async();
                        UI.with(|cell| {
                            if let Some(t) =
                                cell.borrow_mut().as_mut().and_then(|ui| ui.tools.as_mut())
                            {
                                t.status_text =
                                    "サーバー状態と通知を再取得しています...".to_owned();
                            }
                        });
                        redraw_tools();
                    }
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as i32;
            UI.with(|cell| {
                if let Some(t) = cell.borrow_mut().as_mut().and_then(|ui| ui.tools.as_mut()) {
                    t.scroll_y = (t.scroll_y - delta / 3).clamp(0, t.max_scroll);
                }
            });
            redraw_tools();
            0
        }
        WM_CAPTURECHANGED => {
            UI.with(|cell| {
                if let Some(t) = cell.borrow_mut().as_mut().and_then(|ui| ui.tools.as_mut()) {
                    t.dragging = false;
                    t.resizing = None;
                }
            });
            0
        }
        WM_CLOSE => unsafe {
            DestroyWindow(hwnd);
            0
        },
        WM_DESTROY => {
            let standalone = UI.with(|cell| {
                if let Some(ui) = cell.borrow_mut().as_mut() {
                    ui.tools = None;
                    ui.portrait_hwnd.is_null()
                } else {
                    false
                }
            });
            if standalone {
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::PostQuitMessage(0);
                }
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

// ============================================================================
// Notice Popup Card (Frameless Transparent Gold-Bordered Notification)
// ============================================================================

struct NoticePopupState {
    hwnd: HWND,
    title: String,
    message: String,
    close_rc: HitRect,
    open_rc: HitRect,
    stop_voice_rc: Option<HitRect>,
}

thread_local! {
    static NOTICE_POPUP: RefCell<Option<NoticePopupState>> = const { RefCell::new(None) };
}

pub fn show_notice_popup(title: &str, message: &str) {
    let (portrait_hwnd, theme, topmost, suppressed) = UI.with(|cell| {
        let guard = cell.borrow();
        match guard.as_ref() {
            Some(ui) => {
                let bubble_open = ui
                    .bubble
                    .as_ref()
                    .is_some_and(|b| unsafe { IsWindowVisible(b.hwnd) != 0 });
                let quiet = ui.prefs.mute
                    || (ui.prefs.quiet_fullscreen && FULLSCREEN_SUPPRESS.load(Ordering::Acquire))
                    || bubble_open;
                (
                    ui.portrait_hwnd,
                    Theme::for_prefs(&ui.prefs),
                    ui.prefs.window_layer == "front",
                    quiet,
                )
            }
            None => (null_mut(), Theme::dark(), true, false),
        }
    });
    if suppressed {
        return;
    }
    let scale = dpi_scale(portrait_hwnd);
    let area = work_area_rect_for(portrait_hwnd);
    let logical_w = 356i32;
    let body_w = logical_w - 46; // leave 14px right tail + 32px padding
    let title_h = measure_wrapped_height(title, body_w, 13, true).clamp(20, 56);
    let full_msg_h = measure_wrapped_height(message, body_w, 12, false).max(20);
    let clamped = full_msg_h > 130;
    let msg_h = full_msg_h.min(130);
    let more_h = if clamped { 18 } else { 0 };
    let logical_h = (42 + title_h + 6 + msg_h + more_h + 48).clamp(164, 320);

    let pw = dip_to_px(logical_w, scale).min(area.right - area.left);
    let ph = dip_to_px(logical_h, scale).min(area.bottom - area.top);
    let mut pr: RECT = unsafe { zeroed() };
    let (x, y) =
        if !portrait_hwnd.is_null() && unsafe { GetWindowRect(portrait_hwnd, &mut pr) != 0 } {
            let nx = (pr.left - pw - dip_to_px(4, scale)).clamp(area.left, area.right - pw);
            let ny = (pr.top + ((pr.bottom - pr.top) - ph) / 2).clamp(area.top, area.bottom - ph);
            (nx, ny)
        } else {
            (
                area.right - pw - dip_to_px(16, scale),
                area.bottom - ph - dip_to_px(16, scale),
            )
        };

    let existing = NOTICE_POPUP.with(|cell| cell.borrow().as_ref().map(|n| n.hwnd));
    let hwnd = if let Some(h_ex) = existing
        && unsafe { IsWindow(h_ex) != 0 }
    {
        unsafe {
            SetWindowPos(
                h_ex,
                null_mut(),
                x,
                y,
                pw,
                ph,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        h_ex
    } else {
        let hinstance = unsafe { GetModuleHandleW(null()) };
        let class_w = wide(CLASS_NOTICE);
        let mut wc: WNDCLASSW = unsafe { zeroed() };
        wc.lpfnWndProc = Some(notice_wnd_proc);
        wc.hInstance = hinstance;
        wc.hCursor = unsafe { LoadCursorW(null_mut(), IDC_ARROW) };
        wc.lpszClassName = class_w.as_ptr();
        unsafe { RegisterClassW(&wc) };
        const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
        let ex_style = WS_EX_LAYERED
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | if topmost { WS_EX_TOPMOST } else { 0 };
        let title_w = wide("操舵室 通知");
        let h_new = unsafe {
            CreateWindowExW(
                ex_style,
                class_w.as_ptr(),
                title_w.as_ptr(),
                WS_POPUP,
                x,
                y,
                pw,
                ph,
                portrait_hwnd,
                null_mut(),
                hinstance,
                null(),
            )
        };
        if h_new.is_null() {
            return;
        }
        h_new
    };
    let w = px_to_dip(pw, dpi_scale(hwnd)).max(220);
    let h = px_to_dip(ph, dpi_scale(hwnd)).max(120);
    let card_w = w - 18; // leave 14px on right for speech tail pointing at portrait
    let card_h = h - 8;

    let close_rc = HitRect {
        x: card_w - 28,
        y: 12,
        w: 24,
        h: 24,
    };
    let open_rc = HitRect {
        x: card_w - 102,
        y: h - 40,
        w: 92,
        h: 28,
    };
    let speaking = is_voice_speaking();
    let stop_voice_rc = if speaking {
        Some(HitRect {
            x: 16,
            y: h - 40,
            w: 112,
            h: 28,
        })
    } else {
        None
    };
    NOTICE_POPUP.with(|cell| {
        *cell.borrow_mut() = Some(NoticePopupState {
            hwnd,
            title: title.to_owned(),
            message: message.to_owned(),
            close_rc,
            open_rc,
            stop_voice_rc,
        });
    });

    let mut canvas = Canvas::new(w, h);
    let mut texts = Vec::new();
    // Drop shadow
    canvas.fill_rounded_rect(6, 7, card_w, card_h, 16.0, [0x00, 0x00, 0x00, 0x66]);
    canvas.fill_rounded_rect(4, 4, card_w, card_h, 16.0, theme.bg);
    canvas.stroke_rounded_rect(4, 4, card_w, card_h, 16.0, 2.0, theme.gold);
    // Right-pointing speech tail toward portrait
    let tail_cy = h / 2;
    let tail_x0 = 4 + card_w - 2;
    for dy in -12..=12i32 {
        let span = 12 - dy.abs();
        for dx in 0..=span {
            let px = tail_x0 + dx;
            let py = tail_cy + dy;
            if px >= 0 && px < w && py >= 0 && py < h {
                let col = if dx >= span - 1 { theme.gold } else { theme.bg };
                canvas.blend_pixel(px, py, col, 1.0);
            }
        }
    }
    // Header label: 新しいお知らせ
    texts.push(TextDraw {
        text: "新しいお知らせ".to_owned(),
        rect: HitRect {
            x: 16,
            y: 12,
            w: card_w - 50,
            h: 20,
        },
        color: theme.gold,
        font_size: 12,
        bold: true,
        flags: DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
    });
    texts.push(TextDraw {
        text: "✕".to_owned(),
        rect: close_rc,
        color: theme.fg,
        font_size: 13,
        bold: false,
        flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    });
    texts.push(TextDraw {
        text: title.to_owned(),
        rect: HitRect {
            x: 16,
            y: 34,
            w: card_w - 28,
            h: title_h,
        },
        color: theme.fg,
        font_size: 13,
        bold: true,
        flags: DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX,
    });
    texts.push(TextDraw {
        text: message.to_owned(),
        rect: HitRect {
            x: 16,
            y: 38 + title_h,
            w: card_w - 28,
            h: msg_h,
        },
        color: theme.fg,
        font_size: 12,
        bold: false,
        flags: DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX,
    });
    if clamped {
        texts.push(TextDraw {
            text: "続きは「内容を開く」で確認できます。".to_owned(),
            rect: HitRect {
                x: 16,
                y: 40 + title_h + msg_h,
                w: card_w - 28,
                h: 18,
            },
            color: theme.border,
            font_size: 11,
            bold: false,
            flags: DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        });
    }
    if let Some(src) = stop_voice_rc {
        canvas.fill_rounded_rect(src.x, src.y, src.w, src.h, 8.0, theme.close_hover);
        texts.push(TextDraw {
            text: "読み上げを止める".to_owned(),
            rect: src,
            color: [0xFF, 0xFF, 0xFF, 0xFF],
            font_size: 11,
            bold: true,
            flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        });
    }
    canvas.fill_rounded_rect(
        open_rc.x,
        open_rc.y,
        open_rc.w,
        open_rc.h,
        8.0,
        theme.button_bg,
    );
    texts.push(TextDraw {
        text: "内容を開く".to_owned(),
        rect: open_rc,
        color: theme.button_fg,
        font_size: 12,
        bold: true,
        flags: DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    });
    unsafe {
        present_layered(hwnd, &canvas, &texts, None);
        ShowWindow(hwnd, 4 /* SW_SHOWNOACTIVATE */);
    }
}

unsafe extern "system" fn notice_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_LBUTTONUP => {
            let scale = dpi_scale(hwnd);
            let x = px_to_dip((lparam & 0xFFFF) as i16 as i32, scale);
            let y = px_to_dip(((lparam >> 16) & 0xFFFF) as i16 as i32, scale);
            let hit = NOTICE_POPUP.with(|cell| {
                let guard = cell.borrow();
                let n = guard.as_ref()?;
                if n.close_rc.contains(x, y) {
                    Some(0)
                } else if n.open_rc.contains(x, y) {
                    Some(1)
                } else if n.stop_voice_rc.is_some_and(|rc| rc.contains(x, y)) {
                    Some(2)
                } else {
                    None
                }
            });
            match hit {
                Some(0) => unsafe {
                    ShowWindow(hwnd, SW_HIDE);
                },
                Some(1) => {
                    unsafe { ShowWindow(hwnd, SW_HIDE) };
                    open_bubble_window();
                    UI.with(|cell| {
                        if let Some(b) =
                            cell.borrow_mut().as_mut().and_then(|ui| ui.bubble.as_mut())
                        {
                            b.notices_open = true;
                            b.scroll_y = 0;
                        }
                    });
                    redraw_bubble();
                }
                Some(2) => {
                    stop_voice_playback();
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => unsafe {
            ShowWindow(hwnd, SW_HIDE);
            0
        },
        WM_DESTROY => {
            NOTICE_POPUP.with(|cell| {
                *cell.borrow_mut() = None;
            });
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

struct NotesWinState {
    hwnd: HWND,
    edit_hwnd: HWND,
    path: PathBuf,
}

thread_local! {
    static NOTES_WIN: RefCell<Option<NotesWinState>> = const { RefCell::new(None) };
    static NOTES_CLASS_REGISTERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn open_in_app_notes_window(path: &Path) {
    let existing = NOTES_WIN.with(|cell| cell.borrow().as_ref().map(|n| n.hwnd));
    if let Some(hwnd) = existing {
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        }
        return;
    }
    let class_name = wide("SodaNotesWindow");
    let hinst = unsafe { GetModuleHandleW(null()) };
    NOTES_CLASS_REGISTERED.with(|reg| {
        if !reg.get() {
            let wc = WNDCLASSW {
                style: 0x0003,
                lpfnWndProc: Some(notes_wnd_proc),
                hInstance: hinst,
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                lpszClassName: class_name.as_ptr(),
                ..unsafe { zeroed() }
            };
            unsafe { RegisterClassW(&wc) };
            reg.set(true);
        }
    });
    let title = wide("操舵室 クイックメモ (閉じると自動保存)");
    let wa = work_area_rect();
    let nw = 460;
    let nh = 360;
    let nx = wa.left + ((wa.right - wa.left - nw) / 2).max(20);
    let ny = wa.top + ((wa.bottom - wa.top - nh) / 2).max(20);
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class_name.as_ptr(),
            title.as_ptr(),
            0x00CF_0000 | WS_VISIBLE,
            nx,
            ny,
            nw,
            nh,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        )
    };
    if hwnd.is_null() {
        return;
    }
    apply_sodashitsu_window_icon(hwnd);
    let edit_class = wide("EDIT");
    let mut content = fs::read_to_string(path).unwrap_or_default();
    let clip_path = app_data_dir().join("clipboard-history.json");
    if let Ok(bytes) = fs::read(&clip_path)
        && let Ok(items) = serde_json::from_slice::<Vec<String>>(&bytes)
        && !items.is_empty()
        && !content.contains("--- クリップボード履歴 ---")
    {
        content.push_str("\r\n\r\n--- クリップボード履歴 ---\r\n");
        for (i, item) in items.iter().take(10).enumerate() {
            let one_line = item.replace(['\r', '\n'], " ");
            content.push_str(&format!("{}. {}\r\n", i + 1, one_line));
        }
    }
    let content_w = wide(&content);
    let edit_hwnd = unsafe {
        CreateWindowExW(
            0,
            edit_class.as_ptr(),
            content_w.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_VSCROLL | ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN,
            0,
            0,
            440,
            320,
            hwnd,
            null_mut(),
            hinst,
            null_mut(),
        )
    };
    let notes_font = create_ui_font(14, false);
    if !notes_font.is_null() {
        unsafe {
            SendMessageW(edit_hwnd, WM_SETFONT, notes_font as WPARAM, 1);
        }
    }
    NOTES_WIN.with(|cell| {
        *cell.borrow_mut() = Some(NotesWinState {
            hwnd,
            edit_hwnd,
            path: path.to_path_buf(),
        });
    });
}

unsafe extern "system" fn notes_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    const WM_SIZE_MSG: u32 = 0x0005;
    match msg {
        WM_SIZE_MSG => {
            let w = (lparam & 0xFFFF) as i32;
            let h = ((lparam >> 16) & 0xFFFF) as i32;
            NOTES_WIN.with(|cell| {
                if let Some(n) = cell.borrow().as_ref()
                    && !n.edit_hwnd.is_null()
                {
                    unsafe {
                        SetWindowPos(n.edit_hwnd, null_mut(), 0, 0, w, h, SWP_NOZORDER);
                    }
                }
            });
            0
        }
        WM_CLOSE => {
            NOTES_WIN.with(|cell| {
                if let Some(n) = cell.borrow().as_ref()
                    && !n.edit_hwnd.is_null()
                {
                    let len = unsafe { GetWindowTextLengthW(n.edit_hwnd) };
                    if len >= 0 {
                        let mut buf = vec![0u16; (len as usize) + 1];
                        let copied = unsafe {
                            GetWindowTextW(n.edit_hwnd, buf.as_mut_ptr(), buf.len() as i32)
                        };
                        let text = String::from_utf16_lossy(&buf[..copied.max(0) as usize]);
                        let _ = fs::write(&n.path, text.as_bytes());
                    }
                }
            });
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_DESTROY => {
            NOTES_WIN.with(|cell| {
                *cell.borrow_mut() = None;
            });
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
