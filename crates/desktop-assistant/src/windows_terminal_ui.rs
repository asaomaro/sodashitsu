//! Native Win32 interactive Agent Terminal Window (zero WebView2 / Chromium).
//!
//! Connects directly to `soda serve`'s authenticated local management WebSocket
//! via [`crate::terminal_panel::follow`], renders the live styled cell grid in a
//! double-buffered, DPI-aware GDI window, forwards keyboard/paste input via VT
//! encoding, supports mouse-wheel scrollback, and resizes cleanly with the window.
#![cfg(target_os = "windows")]

use crate::{
    terminal_panel::{
        self, Command as TermCommand, CursorShape, KeyInput, Modifiers, ResizeRequest, Target,
        TerminalSnapshot, View, encode_key, encode_paste,
    },
    windows_assistant::AssistantError,
};
use sodashitsu_management_client::loopback::Loopback;
use sodashitsu_protocol::pane_invocation::parse_id;
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::OsStr,
    mem::zeroed,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    process::Command,
    ptr::{null, null_mut},
    sync::{Arc, Mutex},
};
use tokio::sync::{mpsc, oneshot, watch};
use uuid::Uuid;
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        BeginPaint, BitBlt, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateCompatibleBitmap,
        CreateCompatibleDC, CreateFontW, CreatePen, CreateSolidBrush, DEFAULT_CHARSET, DeleteDC,
        DeleteObject, EndPaint, FF_MODERN, FIXED_PITCH, FW_BOLD, FW_NORMAL, FillRect,
        GetTextMetricsW, InvalidateRect, LineTo, MoveToEx, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
        PS_SOLID, SRCCOPY, SelectObject, SetBkMode, SetTextColor, TEXTMETRICW, TRANSPARENT,
        TextOutW,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{
            GetKeyState, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F12,
            VK_HOME, VK_INSERT, VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT,
            VK_TAB, VK_UP,
        },
        WindowsAndMessaging::{
            CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW,
            DispatchMessageW, GetClientRect, GetMessageW, IDC_IBEAM, LoadCursorW, MSG,
            PostMessageW, PostQuitMessage, RegisterClassW, SPI_GETWORKAREA, SW_SHOW,
            SetForegroundWindow, SetWindowTextW, ShowWindow, SystemParametersInfoW,
            TranslateMessage, WM_APP, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
            WM_KEYDOWN, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONDOWN, WM_SIZE, WM_SYSKEYDOWN, WNDCLASSW,
            WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        },
    },
};

const TERM_CLASS: &str = "SodashitsuNativeTerminalWindow";
const WM_APP_TERM_UPDATE: u32 = WM_APP + 42;
const PAD_DIP: i32 = 10;
const BASE_FONT_DIP: i32 = 15;

struct TerminalWinState {
    hwnd: HWND,
    title_base: String,
    view: Arc<Mutex<View>>,
    cmd_tx: mpsc::Sender<TermCommand>,
    stop_tx: Option<oneshot::Sender<()>>,
    scroll_offset: usize,
    last_cols: u16,
    last_rows: u16,
    quit_on_destroy: bool,
    high_surrogate: Option<u16>,
}

thread_local! {
    static TERM_CLASS_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
    static TERM_WINDOWS: RefCell<HashMap<isize, TerminalWinState>> = RefCell::new(HashMap::new());
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn colorref(rgb: [u8; 3]) -> COLORREF {
    (rgb[0] as u32) | ((rgb[1] as u32) << 8) | ((rgb[2] as u32) << 16)
}

fn dpi_scale(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        1.0
    } else {
        (dpi as f32 / 96.0).clamp(1.0, 4.0)
    }
}

fn dip_to_px(dip: i32, scale: f32) -> i32 {
    ((dip as f32) * scale).round() as i32
}

fn ensure_terminal_class() {
    TERM_CLASS_REGISTERED.with(|reg| {
        if *reg.borrow() {
            return;
        }
        unsafe {
            let hinst = GetModuleHandleW(null());
            let cls = wide(TERM_CLASS);
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
                lpfnWndProc: Some(terminal_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), IDC_IBEAM),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: cls.as_ptr(),
            };
            RegisterClassW(&wc);
        }
        *reg.borrow_mut() = true;
    });
}

fn create_mono_font(px_height: i32, bold: bool) -> *mut core::ffi::c_void {
    let face = wide("BIZ UDGothic");
    unsafe {
        CreateFontW(
            -px_height.max(8),
            0,
            0,
            0,
            if bold {
                FW_BOLD as i32
            } else {
                FW_NORMAL as i32
            },
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            (FIXED_PITCH | FF_MODERN) as u32,
            face.as_ptr(),
        )
    }
}

fn read_clipboard_text() -> Option<String> {
    let out = Command::new("powershell.exe")
        .creation_flags(0x0800_0000)
        .args(["-NoProfile", "-Command", "Get-Clipboard -Raw"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn current_modifiers() -> Modifiers {
    unsafe {
        Modifiers {
            ctrl: (GetKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0,
            alt: (GetKeyState(VK_MENU as i32) as u16 & 0x8000) != 0,
            shift: (GetKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0,
        }
    }
}

fn spawn_terminal_driver(
    hwnd_raw: usize,
    server_url: String,
    session: String,
    workspace_id: Uuid,
    pane_id: Uuid,
    run_id_opt: Option<Uuid>,
    view: Arc<Mutex<View>>,
    cmd_rx: mpsc::Receiver<TermCommand>,
    stop_rx: oneshot::Receiver<()>,
) {
    std::thread::spawn(move || {
        let notify_view = Arc::clone(&view);
        let notify_ui = move |v: View| {
            if let Ok(mut guard) = notify_view.lock() {
                *guard = v;
            }
            unsafe {
                PostMessageW(hwnd_raw as HWND, WM_APP_TERM_UPDATE, 0, 0);
            }
        };

        let endpoint = match Loopback::parse(&server_url) {
            Ok(ep) => ep,
            Err(_) => {
                notify_ui(View::Disconnected(format!(
                    "サーバーURLが無効です: {server_url}"
                )));
                return;
            }
        };

        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(r) => r,
            Err(e) => {
                notify_ui(View::Disconnected(format!("ランタイム起動エラー: {e}")));
                return;
            }
        };

        rt.block_on(async move {
            let run_id = match run_id_opt {
                Some(id) => id,
                None => {
                    let path = format!("/api/v1/panes/{pane_id}/status");
                    match endpoint.api_get(&session, &path).await {
                        Ok(resp) if resp.status.as_u16() == 200 => {
                            let val: serde_json::Value =
                                serde_json::from_slice(&resp.body).unwrap_or_default();
                            let status = val.get("status").and_then(|v| v.as_str()).unwrap_or("");
                            let rid = val
                                .get("run_id")
                                .and_then(|v| v.as_str())
                                .and_then(parse_id);
                            if status == "running" {
                                match rid {
                                    Some(id) => id,
                                    None => {
                                        notify_ui(View::StaleRun);
                                        return;
                                    }
                                }
                            } else {
                                notify_ui(View::StaleRun);
                                return;
                            }
                        }
                        Ok(resp) if resp.status.as_u16() == 401 || resp.status.as_u16() == 403 => {
                            notify_ui(View::AuthorizationRequired);
                            return;
                        }
                        Ok(_) => {
                            notify_ui(View::StaleRun);
                            return;
                        }
                        Err(_) => {
                            notify_ui(View::Disconnected(
                                "サーバーへ接続できませんでした".to_owned(),
                            ));
                            return;
                        }
                    }
                }
            };

            let target = Target {
                workspace_id,
                pane_id,
                run_id,
            };
            let (updates_tx, mut updates_rx) = watch::channel(View::Connecting);
            let view_clone = Arc::clone(&view);
            let forward_task = tokio::spawn(async move {
                loop {
                    let next = updates_rx.borrow_and_update().clone();
                    if let Ok(mut guard) = view_clone.lock() {
                        *guard = next;
                    }
                    unsafe {
                        PostMessageW(hwnd_raw as HWND, WM_APP_TERM_UPDATE, 0, 0);
                    }
                    if updates_rx.changed().await.is_err() {
                        break;
                    }
                }
            });

            terminal_panel::follow(endpoint, &session, target, updates_tx, cmd_rx, stop_rx).await;
            let _ = forward_task.await;
        });
    });
}

fn create_terminal_window_inner(
    server_url: String,
    session: String,
    workspace_id: Uuid,
    pane_id: Uuid,
    run_id: Option<Uuid>,
    title_hint: String,
    quit_on_destroy: bool,
) -> Result<HWND, AssistantError> {
    ensure_terminal_class();

    let title_base = if title_hint.trim().is_empty() {
        format!("Sodashitsu 端末 ({})", &pane_id.to_string()[..8])
    } else {
        format!("Sodashitsu 端末 - {}", title_hint.trim())
    };

    let hwnd = unsafe {
        let hinst = GetModuleHandleW(null());
        let cls = wide(TERM_CLASS);
        let title_w = wide(&title_base);

        let mut wa: RECT = zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut wa as *mut RECT).cast(), 0);
        let default_w = 960i32;
        let default_h = 620i32;
        let x = if wa.right > wa.left {
            wa.left + ((wa.right - wa.left) - default_w).max(40) / 2
        } else {
            CW_USEDEFAULT
        };
        let y = if wa.bottom > wa.top {
            wa.top + ((wa.bottom - wa.top) - default_h).max(40) / 2
        } else {
            CW_USEDEFAULT
        };

        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            title_w.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            x,
            y,
            default_w,
            default_h,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if hwnd.is_null() {
            return Err(AssistantError::Failed(
                "failed to create native terminal window".to_owned(),
            ));
        }

        // Re-scale initial window size cleanly for HiDPI monitors (e.g. 150% / 200%).
        let scale = dpi_scale(hwnd);
        if (scale - 1.0).abs() > 0.05 {
            let scaled_w = dip_to_px(880, scale).min((wa.right - wa.left - 40).max(640));
            let scaled_h = dip_to_px(560, scale).min((wa.bottom - wa.top - 40).max(420));
            let sx = wa.left + ((wa.right - wa.left) - scaled_w).max(0) / 2;
            let sy = wa.top + ((wa.bottom - wa.top) - scaled_h).max(0) / 2;
            windows_sys::Win32::UI::WindowsAndMessaging::SetWindowPos(
                hwnd,
                null_mut(),
                sx,
                sy,
                scaled_w,
                scaled_h,
                0,
            );
        }

        hwnd
    };

    let view = Arc::new(Mutex::new(View::Connecting));
    let (cmd_tx, cmd_rx) = mpsc::channel(128);
    let (stop_tx, stop_rx) = oneshot::channel();

    TERM_WINDOWS.with(|map| {
        map.borrow_mut().insert(
            hwnd as isize,
            TerminalWinState {
                hwnd,
                title_base: title_base.clone(),
                view: Arc::clone(&view),
                cmd_tx,
                stop_tx: Some(stop_tx),
                scroll_offset: 0,
                last_cols: 0,
                last_rows: 0,
                quit_on_destroy,
                high_surrogate: None,
            },
        );
    });

    spawn_terminal_driver(
        hwnd as usize,
        server_url,
        session,
        workspace_id,
        pane_id,
        run_id,
        view,
        cmd_rx,
        stop_rx,
    );

    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        InvalidateRect(hwnd, null(), 0);
    }
    sync_terminal_size(hwnd);

    Ok(hwnd)
}

/// Open a non-blocking live native Win32 Terminal Window inside the existing assistant UI loop.
pub fn open_terminal_window(
    server_url: String,
    session: String,
    workspace_id: Uuid,
    pane_id: Uuid,
    run_id: Option<Uuid>,
    title_hint: String,
) {
    let _ = create_terminal_window_inner(
        server_url,
        session,
        workspace_id,
        pane_id,
        run_id,
        title_hint,
        false,
    );
}

/// Run a standalone live native Win32 Terminal Window until the user closes it.
pub fn run_terminal_window_blocking(
    server_url: String,
    session: String,
    workspace_id: Uuid,
    pane_id: Uuid,
    run_id: Uuid,
) -> Result<(), AssistantError> {
    let _hwnd = create_terminal_window_inner(
        server_url,
        session,
        workspace_id,
        pane_id,
        Some(run_id),
        String::new(),
        true,
    )?;

    unsafe {
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn measure_cell(hwnd: HWND) -> (i32, i32, f32) {
    let scale = dpi_scale(hwnd);
    let font_px = dip_to_px(BASE_FONT_DIP, scale).max(10);
    unsafe {
        let hdc = windows_sys::Win32::Graphics::Gdi::GetDC(hwnd);
        let font = create_mono_font(font_px, false);
        let old = SelectObject(hdc, font);
        let mut tm: TEXTMETRICW = zeroed();
        GetTextMetricsW(hdc, &mut tm);
        SelectObject(hdc, old);
        DeleteObject(font);
        windows_sys::Win32::Graphics::Gdi::ReleaseDC(hwnd, hdc);
        let cw = tm.tmAveCharWidth.max(6);
        let ch = (tm.tmHeight + tm.tmExternalLeading + 2).max(12);
        (cw, ch, scale)
    }
}

fn sync_terminal_size(hwnd: HWND) {
    let mut rc: RECT = unsafe { zeroed() };
    unsafe {
        GetClientRect(hwnd, &mut rc);
    }
    let client_w = (rc.right - rc.left).max(0);
    let client_h = (rc.bottom - rc.top).max(0);
    if client_w < 32 || client_h < 32 {
        return;
    }

    let (cw, ch, scale) = measure_cell(hwnd);
    let pad = dip_to_px(PAD_DIP, scale);
    let usable_w = (client_w - pad * 2).max(cw * 2);
    let usable_h = (client_h - pad * 2).max(ch);
    let cols = ((usable_w / cw) as u16).clamp(terminal_panel::MIN_COLS, terminal_panel::MAX_COLS);
    let rows = ((usable_h / ch) as u16).clamp(terminal_panel::MIN_ROWS, terminal_panel::MAX_ROWS);

    TERM_WINDOWS.with(|map| {
        if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
            if st.last_cols != cols || st.last_rows != rows {
                st.last_cols = cols;
                st.last_rows = rows;
                let req = ResizeRequest::clamped(
                    cols,
                    rows,
                    usable_w.min(u16::MAX as i32) as u16,
                    usable_h.min(u16::MAX as i32) as u16,
                );
                let _ = st.cmd_tx.try_send(TermCommand::Resize(req));
                let title = format!("{} ({cols}x{rows})", st.title_base);
                let tw = wide(&title);
                unsafe {
                    SetWindowTextW(st.hwnd, tw.as_ptr());
                }
            }
        }
    });
}

fn paint_terminal(hwnd: HWND) {
    let (view, scroll_offset) = TERM_WINDOWS.with(|map| {
        let borrow = map.borrow();
        if let Some(st) = borrow.get(&(hwnd as isize)) {
            let v = st
                .view
                .lock()
                .map(|g| g.clone())
                .unwrap_or(View::Connecting);
            (v, st.scroll_offset)
        } else {
            (View::Connecting, 0)
        }
    });

    unsafe {
        let mut ps: PAINTSTRUCT = zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc: RECT = zeroed();
        GetClientRect(hwnd, &mut rc);
        let w = (rc.right - rc.left).max(1);
        let h = (rc.bottom - rc.top).max(1);

        let mem_dc = CreateCompatibleDC(hdc);
        let mem_bmp = CreateCompatibleBitmap(hdc, w, h);
        let old_bmp = SelectObject(mem_dc, mem_bmp);

        let scale = dpi_scale(hwnd);
        let pad = dip_to_px(PAD_DIP, scale);
        let font_px = dip_to_px(BASE_FONT_DIP, scale).max(10);
        let font_normal = create_mono_font(font_px, false);
        let font_bold = create_mono_font(font_px, true);
        let old_font = SelectObject(mem_dc, font_normal);
        let mut tm: TEXTMETRICW = zeroed();
        GetTextMetricsW(mem_dc, &mut tm);
        let cw = tm.tmAveCharWidth.max(6);
        let ch = (tm.tmHeight + tm.tmExternalLeading + 2).max(12);
        SetBkMode(mem_dc, TRANSPARENT as i32);

        let default_bg = view
            .snapshot()
            .map(|s| s.host_palette.background)
            .unwrap_or([0x0d, 0x11, 0x17]);
        let bg_brush = CreateSolidBrush(colorref(default_bg));
        FillRect(mem_dc, &rc, bg_brush);
        DeleteObject(bg_brush);

        if let Some(snap) = view.snapshot() {
            draw_snapshot(
                mem_dc,
                snap,
                scroll_offset,
                pad,
                cw,
                ch,
                font_normal,
                font_bold,
            );
            if scroll_offset > 0 {
                draw_banner(
                    mem_dc,
                    w,
                    pad,
                    ch,
                    font_bold,
                    [0x1f, 0x2b, 0x45],
                    [0x79, 0xc0, 0xff],
                    &format!("↑ スクロールバック: {scroll_offset}行（ホイール下で最新へ）"),
                );
            }
        }

        // Status overlay when connecting, exited, or disconnected
        match &view {
            View::Connecting => {
                draw_banner(
                    mem_dc,
                    w,
                    pad,
                    ch,
                    font_bold,
                    [0x16, 0x1b, 0x22],
                    [0xe6, 0xed, 0xf3],
                    "端末セッションへ接続中...",
                );
            }
            View::Exited { code, .. } => {
                let msg = match code {
                    Some(c) => format!("プロセスは終了しました (exit code: {c})"),
                    None => "プロセスは終了しました".to_owned(),
                };
                draw_banner(
                    mem_dc,
                    w,
                    pad,
                    ch,
                    font_bold,
                    [0x3a, 0x24, 0x14],
                    [0xf5, 0xc4, 0x51],
                    &msg,
                );
            }
            View::StaleRun => {
                draw_banner(
                    mem_dc,
                    w,
                    pad,
                    ch,
                    font_bold,
                    [0x3b, 0x1d, 0x1e],
                    [0xff, 0x7b, 0x72],
                    "対象のペインは終了しているか、別の実行へ切り替わりました。",
                );
            }
            View::AuthorizationRequired => {
                draw_banner(
                    mem_dc,
                    w,
                    pad,
                    ch,
                    font_bold,
                    [0x3b, 0x1d, 0x1e],
                    [0xff, 0x7b, 0x72],
                    "認証が必要です（SODA_SESSION を確認してください）。",
                );
            }
            View::Disconnected(msg) => {
                draw_banner(
                    mem_dc,
                    w,
                    pad,
                    ch,
                    font_bold,
                    [0x3b, 0x1d, 0x1e],
                    [0xff, 0x7b, 0x72],
                    &format!("切断されました: {msg}"),
                );
            }
            View::Connected(_) => {}
        }

        BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);

        SelectObject(mem_dc, old_font);
        DeleteObject(font_normal);
        DeleteObject(font_bold);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(mem_bmp);
        DeleteDC(mem_dc);
        EndPaint(hwnd, &ps);
    }
}

unsafe fn draw_banner(
    dc: *mut core::ffi::c_void,
    win_w: i32,
    pad: i32,
    ch: i32,
    font_bold: *mut core::ffi::c_void,
    bg: [u8; 3],
    fg: [u8; 3],
    text: &str,
) {
    let banner_h = ch + pad;
    let rc = RECT {
        left: 0,
        top: 0,
        right: win_w,
        bottom: banner_h,
    };
    let brush = unsafe { CreateSolidBrush(colorref(bg)) };
    unsafe {
        FillRect(dc, &rc, brush);
        DeleteObject(brush);
        SelectObject(dc, font_bold);
        SetTextColor(dc, colorref(fg));
        let wtext = wide(text);
        TextOutW(dc, pad, pad / 2, wtext.as_ptr(), (wtext.len() - 1) as i32);
    }
}

unsafe fn draw_snapshot(
    dc: *mut core::ffi::c_void,
    snap: &TerminalSnapshot,
    scroll_offset: usize,
    pad: i32,
    cw: i32,
    ch: i32,
    font_normal: *mut core::ffi::c_void,
    font_bold: *mut core::ffi::c_void,
) {
    let default_bg = snap.host_palette.background;
    let visible = snap.visible_lines(scroll_offset);
    let mut is_bold = false;

    for (row_idx, row) in visible.iter().enumerate() {
        let y = pad + (row_idx as i32) * ch;
        for (col, width, slice, style) in row.cell_entries() {
            if width == 0 {
                continue;
            }
            let x = pad + (col as i32) * cw;
            let cell_w = cw * i32::from(width.max(1));

            let mut fg = snap.resolve_color(style.foreground);
            let mut bg = snap.resolve_color(style.background);
            if style.inverse {
                std::mem::swap(&mut fg, &mut bg);
            }
            if style.dim {
                fg = [
                    ((u16::from(fg[0]) * 2) / 3) as u8,
                    ((u16::from(fg[1]) * 2) / 3) as u8,
                    ((u16::from(fg[2]) * 2) / 3) as u8,
                ];
            }

            if bg != default_bg {
                let rc = RECT {
                    left: x,
                    top: y,
                    right: x + cell_w,
                    bottom: y + ch,
                };
                let brush = unsafe { CreateSolidBrush(colorref(bg)) };
                unsafe {
                    FillRect(dc, &rc, brush);
                    DeleteObject(brush);
                }
            }

            if !style.hidden && !slice.is_empty() && slice != " " {
                if style.bold != is_bold {
                    unsafe {
                        SelectObject(dc, if style.bold { font_bold } else { font_normal });
                    }
                    is_bold = style.bold;
                }
                unsafe {
                    SetTextColor(dc, colorref(fg));
                    let wchars: Vec<u16> = slice.encode_utf16().collect();
                    TextOutW(dc, x, y, wchars.as_ptr(), wchars.len() as i32);
                }
            }

            if style.underline != terminal_panel::Underline::None {
                let ucolor = style
                    .underline_color
                    .map(|c| snap.resolve_color(c))
                    .unwrap_or(fg);
                let pen = unsafe { CreatePen(PS_SOLID as i32, 1, colorref(ucolor)) };
                let old_pen = unsafe { SelectObject(dc, pen) };
                unsafe {
                    MoveToEx(dc, x, y + ch - 2, null_mut());
                    LineTo(dc, x + cell_w, y + ch - 2);
                    SelectObject(dc, old_pen);
                    DeleteObject(pen);
                }
            }

            if style.strikethrough {
                let pen = unsafe { CreatePen(PS_SOLID as i32, 1, colorref(fg)) };
                let old_pen = unsafe { SelectObject(dc, pen) };
                unsafe {
                    MoveToEx(dc, x, y + ch / 2, null_mut());
                    LineTo(dc, x + cell_w, y + ch / 2);
                    SelectObject(dc, old_pen);
                    DeleteObject(pen);
                }
            }
        }
    }

    // Draw cursor when viewing live bottom screen
    if scroll_offset == 0 && snap.cursor.visible && snap.cursor.shape != CursorShape::Hidden {
        let (c_col, c_row) = snap.cursor_pos;
        if c_row < snap.rows && c_col < snap.cols {
            let x = pad + (c_col as i32) * cw;
            let y = pad + (c_row as i32) * ch;
            let cur_color = snap.host_palette.cursor;
            match snap.cursor.shape {
                CursorShape::Block => {
                    let rc = RECT {
                        left: x,
                        top: y,
                        right: x + cw,
                        bottom: y + ch,
                    };
                    let brush = unsafe { CreateSolidBrush(colorref(cur_color)) };
                    unsafe {
                        FillRect(dc, &rc, brush);
                        DeleteObject(brush);
                    }
                }
                CursorShape::Underline => {
                    let rc = RECT {
                        left: x,
                        top: y + ch - 3,
                        right: x + cw,
                        bottom: y + ch,
                    };
                    let brush = unsafe { CreateSolidBrush(colorref(cur_color)) };
                    unsafe {
                        FillRect(dc, &rc, brush);
                        DeleteObject(brush);
                    }
                }
                CursorShape::Beam => {
                    let rc = RECT {
                        left: x,
                        top: y,
                        right: x + 2,
                        bottom: y + ch,
                    };
                    let brush = unsafe { CreateSolidBrush(colorref(cur_color)) };
                    unsafe {
                        FillRect(dc, &rc, brush);
                        DeleteObject(brush);
                    }
                }
                CursorShape::HollowBlock => {
                    let pen = unsafe { CreatePen(PS_SOLID as i32, 1, colorref(cur_color)) };
                    let old_pen = unsafe { SelectObject(dc, pen) };
                    unsafe {
                        MoveToEx(dc, x, y, null_mut());
                        LineTo(dc, x + cw - 1, y);
                        LineTo(dc, x + cw - 1, y + ch - 1);
                        LineTo(dc, x, y + ch - 1);
                        LineTo(dc, x, y);
                        SelectObject(dc, old_pen);
                        DeleteObject(pen);
                    }
                }
                CursorShape::Hidden => {}
            }
        }
    }
}

fn send_paste_to_terminal(hwnd: HWND) {
    let Some(text) = read_clipboard_text() else {
        return;
    };
    TERM_WINDOWS.with(|map| {
        if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
            let modes = st.view.lock().map(|v| v.input_modes()).unwrap_or_default();
            let bytes = encode_paste(&text, modes.bracketed_paste);
            if !bytes.is_empty() {
                st.scroll_offset = 0;
                let _ = st.cmd_tx.try_send(TermCommand::Input(bytes));
            }
        }
    });
    unsafe {
        InvalidateRect(hwnd, null(), 0);
    }
}

unsafe extern "system" fn terminal_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_APP_TERM_UPDATE => {
            unsafe {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_SIZE | WM_DPICHANGED => {
            sync_terminal_size(hwnd);
            unsafe {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_PAINT => {
            paint_terminal(hwnd);
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as i32;
            let lines = (delta / 120) * 3;
            TERM_WINDOWS.with(|map| {
                if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                    let max_scroll = st
                        .view
                        .lock()
                        .ok()
                        .and_then(|v| v.snapshot().map(|s| s.max_scroll_offset()))
                        .unwrap_or(0);
                    if lines > 0 {
                        st.scroll_offset = st
                            .scroll_offset
                            .saturating_add(lines as usize)
                            .min(max_scroll);
                    } else if lines < 0 {
                        st.scroll_offset = st.scroll_offset.saturating_sub((-lines) as usize);
                    }
                }
            });
            unsafe {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_RBUTTONDOWN => {
            send_paste_to_terminal(hwnd);
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = wparam as u16;
            let mods = current_modifiers();

            // Ctrl+Shift+V => paste from clipboard
            if mods.ctrl && mods.shift && vk == b'V' as u16 {
                send_paste_to_terminal(hwnd);
                return 0;
            }
            // Shift+PageUp / Shift+PageDown => local scrollback
            if mods.shift && (vk == VK_PRIOR || vk == VK_NEXT) {
                TERM_WINDOWS.with(|map| {
                    if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                        let (max_scroll, page) = st
                            .view
                            .lock()
                            .ok()
                            .and_then(|v| {
                                v.snapshot().map(|s| {
                                    (s.max_scroll_offset(), s.rows.saturating_sub(2).max(1))
                                })
                            })
                            .unwrap_or((0, 10));
                        if vk == VK_PRIOR {
                            st.scroll_offset =
                                st.scroll_offset.saturating_add(page).min(max_scroll);
                        } else {
                            st.scroll_offset = st.scroll_offset.saturating_sub(page);
                        }
                    }
                });
                unsafe {
                    InvalidateRect(hwnd, null(), 0);
                }
                return 0;
            }

            let key = match vk {
                VK_RETURN => Some(KeyInput::Enter),
                VK_BACK => Some(KeyInput::Backspace),
                VK_TAB => Some(if mods.shift {
                    KeyInput::BackTab
                } else {
                    KeyInput::Tab
                }),
                VK_ESCAPE => Some(KeyInput::Escape),
                VK_UP => Some(KeyInput::Up),
                VK_DOWN => Some(KeyInput::Down),
                VK_LEFT => Some(KeyInput::Left),
                VK_RIGHT => Some(KeyInput::Right),
                VK_HOME => Some(KeyInput::Home),
                VK_END => Some(KeyInput::End),
                VK_PRIOR => Some(KeyInput::PageUp),
                VK_NEXT => Some(KeyInput::PageDown),
                VK_INSERT => Some(KeyInput::Insert),
                VK_DELETE => Some(KeyInput::Delete),
                k if (VK_F1..=VK_F12).contains(&k) => Some(KeyInput::F((k - VK_F1 + 1) as u8)),
                k if mods.ctrl && (b'A' as u16..=b'Z' as u16).contains(&k) => {
                    Some(KeyInput::Char((k as u8) as char))
                }
                _ => None,
            };

            if let Some(key_input) = key {
                TERM_WINDOWS.with(|map| {
                    if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                        let modes = st.view.lock().map(|v| v.input_modes()).unwrap_or_default();
                        if let Some(bytes) = encode_key(key_input, mods, modes) {
                            st.scroll_offset = 0;
                            let _ = st.cmd_tx.try_send(TermCommand::Input(bytes));
                        }
                    }
                });
                unsafe {
                    InvalidateRect(hwnd, null(), 0);
                }
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_CHAR => {
            let code = wparam as u16;
            let mods = current_modifiers();
            // Control keys (< 0x20) and DEL (0x7f) are handled in WM_KEYDOWN.
            if mods.ctrl || code < 0x20 || code == 0x7f {
                return 0;
            }

            let ch_opt = TERM_WINDOWS.with(|map| {
                let mut borrow = map.borrow_mut();
                let st = borrow.get_mut(&(hwnd as isize))?;
                if (0xD800..=0xDBFF).contains(&code) {
                    st.high_surrogate = Some(code);
                    return None;
                }
                if (0xDC00..=0xDFFF).contains(&code) {
                    if let Some(hi) = st.high_surrogate.take() {
                        return std::char::decode_utf16([hi, code])
                            .next()
                            .and_then(|r| r.ok());
                    }
                    return None;
                }
                st.high_surrogate = None;
                char::from_u32(u32::from(code))
            });

            if let Some(ch) = ch_opt {
                TERM_WINDOWS.with(|map| {
                    if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                        let modes = st.view.lock().map(|v| v.input_modes()).unwrap_or_default();
                        let char_mods = Modifiers {
                            ctrl: false,
                            alt: mods.alt,
                            shift: false,
                        };
                        if let Some(bytes) = encode_key(KeyInput::Char(ch), char_mods, modes) {
                            st.scroll_offset = 0;
                            let _ = st.cmd_tx.try_send(TermCommand::Input(bytes));
                        }
                    }
                });
                unsafe {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_CLOSE => {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            let should_quit = TERM_WINDOWS.with(|map| {
                if let Some(mut st) = map.borrow_mut().remove(&(hwnd as isize)) {
                    if let Some(stop_tx) = st.stop_tx.take() {
                        let _ = stop_tx.send(());
                    }
                    st.quit_on_destroy
                } else {
                    false
                }
            });
            if should_quit {
                unsafe {
                    PostQuitMessage(0);
                }
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
