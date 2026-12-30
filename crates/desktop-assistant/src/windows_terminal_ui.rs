//! Native Win32 interactive Agent Terminal Window (zero WebView2 / Chromium).
//!
//! Styled to match the other Sodashitsu Desktop Assistant native windows (frameless
//! theme-aware dark navy / 19-color-theme chrome, gold accent header badge, rounded
//! action buttons, interactive scrollbar, 8-edge resize, and drag-move header) while
//! rendering the live styled cell grid from [`crate::terminal_panel::follow`].
#![cfg(target_os = "windows")]

use crate::{
    terminal_panel::{
        self, Command as TermCommand, CursorShape, KeyInput, Modifiers, ResizeRequest, Target,
        TerminalSnapshot, View, encode_key, encode_paste,
    },
    windows_assistant::AssistantError,
    windows_native_ui::{TerminalChromeTheme, current_terminal_chrome_theme, open_url_in_browser},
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
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CLEARTYPE_QUALITY,
        CLIP_DEFAULT_PRECIS, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
        CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_CENTER,
        DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DeleteDC,
        DeleteObject, DrawTextW, EndPaint, FF_MODERN, FF_SWISS, FIXED_PITCH, FW_BOLD, FW_NORMAL,
        FillRect, GetDC, GetTextMetricsW, HALFTONE, InvalidateRect, LineTo, MoveToEx,
        OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, ReleaseDC, RoundRect, SRCCOPY, ScreenToClient,
        SelectObject, SetBkMode, SetStretchBltMode, SetTextColor, StretchDIBits, TEXTMETRICW,
        TRANSPARENT, TextOutW,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{
            GetKeyState, ReleaseCapture, SetCapture, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN,
            VK_END, VK_ESCAPE, VK_F1, VK_F12, VK_HOME, VK_INSERT, VK_LEFT, VK_MENU, VK_NEXT,
            VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_TAB, VK_UP,
        },
        Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP},
        WindowsAndMessaging::{
            CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW,
            DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW, GetWindowRect, HTBOTTOM,
            HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT,
            HTTOPRIGHT, IDC_ARROW, LoadCursorW, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
            SPI_GETWORKAREA, SW_SHOW, SetForegroundWindow, SetWindowPos, SetWindowTextW,
            ShowWindow, SystemParametersInfoW, TranslateMessage, WM_APP, WM_CAPTURECHANGED,
            WM_CHAR, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_DROPFILES, WM_ERASEBKGND,
            WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
            WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_PAINT,
            WM_RBUTTONDOWN, WM_SIZE, WM_SYSKEYDOWN, WNDCLASSW, WS_CLIPCHILDREN, WS_MAXIMIZEBOX,
            WS_MINIMIZEBOX, WS_POPUP, WS_VISIBLE,
        },
    },
};

#[repr(C)]
struct CompositionForm {
    dw_style: u32,
    pt_current_pos: POINT,
    rc_area: RECT,
}

const CFS_POINT: u32 = 0x0002;

#[link(name = "imm32")]
unsafe extern "system" {
    fn ImmGetContext(hwnd: HWND) -> *mut core::ffi::c_void;
    fn ImmSetCompositionWindow(
        himc: *mut core::ffi::c_void,
        lp_comp_form: *const CompositionForm,
    ) -> i32;
    fn ImmReleaseContext(hwnd: HWND, himc: *mut core::ffi::c_void) -> i32;
}

const CF_UNICODETEXT: u32 = 13;

#[link(name = "user32")]
unsafe extern "system" {
    fn OpenClipboard(hwnd_new_owner: HWND) -> i32;
    fn CloseClipboard() -> i32;
    fn GetClipboardData(u_format: u32) -> *mut core::ffi::c_void;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalLock(h_mem: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    fn GlobalUnlock(h_mem: *mut core::ffi::c_void) -> i32;
}

const TERM_CLASS: &str = "SodashitsuNativeTerminalWindow";
const WM_APP_TERM_UPDATE: u32 = WM_APP + 42;

// Layout constants in logical DIPs (matching Bubble / Settings / Tools windows)
const HEADER_H_DIP: i32 = 48;
const FOOTER_H_DIP: i32 = 24;
const OUTER_PAD_DIP: i32 = 10;
const INNER_PAD_DIP: i32 = 8;
const SCROLLBAR_W_DIP: i32 = 10;
const RESIZE_EDGE_DIP: i32 = 6;
const BASE_FONT_DIP: i32 = 15;
const MIN_WIN_W_DIP: i32 = 520;
const MIN_WIN_H_DIP: i32 = 340;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeaderAction {
    Paste,
    OpenBrowser,
    Maximize,
    Close,
}

#[derive(Clone, Copy, Debug, Default)]
struct PxRect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl PxRect {
    fn contains(self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
    fn to_win_rect(self) -> RECT {
        RECT {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct ScrollbarDrag {
    grab_offset_y: i32,
}

struct DecodedImage {
    data_b64_len: usize,
    width: u32,
    height: u32,
    bgra: Vec<u8>,
}

fn decode_base64_std(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => return None,
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
}

fn decode_png_to_bgra(b64: &str) -> Option<DecodedImage> {
    let png_bytes = decode_base64_std(b64)?;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(&png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut raw = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut raw).ok()?;
    let w = info.width;
    let h = info.height;
    let pixels = (w as usize).checked_mul(h as usize)?;
    let mut bgra = vec![0u8; pixels * 4];
    match info.color_type {
        png::ColorType::Rgba => {
            for (src, dst) in raw[..pixels * 4]
                .chunks_exact(4)
                .zip(bgra.chunks_exact_mut(4))
            {
                dst[0] = src[2];
                dst[1] = src[1];
                dst[2] = src[0];
                dst[3] = src[3];
            }
        }
        png::ColorType::Rgb => {
            for (src, dst) in raw[..pixels * 3]
                .chunks_exact(3)
                .zip(bgra.chunks_exact_mut(4))
            {
                dst[0] = src[2];
                dst[1] = src[1];
                dst[2] = src[0];
                dst[3] = 255;
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for (src, dst) in raw[..pixels * 2]
                .chunks_exact(2)
                .zip(bgra.chunks_exact_mut(4))
            {
                dst[0] = src[0];
                dst[1] = src[0];
                dst[2] = src[0];
                dst[3] = src[1];
            }
        }
        png::ColorType::Grayscale => {
            for (&g, dst) in raw[..pixels].iter().zip(bgra.chunks_exact_mut(4)) {
                dst[0] = g;
                dst[1] = g;
                dst[2] = g;
                dst[3] = 255;
            }
        }
        _ => return None,
    }
    Some(DecodedImage {
        data_b64_len: b64.len(),
        width: w,
        height: h,
        bgra,
    })
}

struct TerminalWinState {
    hwnd: HWND,
    server_url: String,
    subtitle_base: String,
    view: Arc<Mutex<View>>,
    cmd_tx: mpsc::Sender<TermCommand>,
    stop_tx: Option<oneshot::Sender<()>>,
    scroll_offset: usize,
    last_cols: u16,
    last_rows: u16,
    quit_on_destroy: bool,
    high_surrogate: Option<u16>,
    maximized: bool,
    restore_rect: Option<RECT>,
    hover: Option<HeaderAction>,
    header_hits: Vec<(PxRect, HeaderAction)>,
    scrollbar_track: Option<PxRect>,
    scrollbar_thumb: Option<PxRect>,
    scrollbar_drag: Option<ScrollbarDrag>,
    selection: Option<((usize, usize), (usize, usize))>,
    selecting: bool,
    status_toast: Option<(std::time::Instant, String)>,
    search_open: bool,
    search_query: String,
    search_not_found: bool,
    search_last_pos: Option<(usize, usize)>,
    copy_mode: bool,
    copy_cursor: (usize, usize),
    copy_anchor: Option<(usize, usize)>,
    prefix_armed: bool,
    image_cache: HashMap<String, Arc<DecodedImage>>,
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
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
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

fn create_ui_font(px_height: i32, bold: bool) -> *mut core::ffi::c_void {
    let face = wide("Yu Gothic UI");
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
            (DEFAULT_PITCH | FF_SWISS) as u32,
            face.as_ptr(),
        )
    }
}

fn read_clipboard_text() -> Option<String> {
    unsafe {
        if OpenClipboard(null_mut()) == 0 {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT);
        let result = if !handle.is_null() {
            let ptr = GlobalLock(handle) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while len < 1_048_576 && *ptr.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                let text = String::from_utf16_lossy(slice);
                GlobalUnlock(handle);
                if text.is_empty() { None } else { Some(text) }
            } else {
                None
            }
        } else {
            None
        };
        CloseClipboard();
        result
    }
}

fn read_clipboard_image_png() -> Option<Vec<u8>> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("soda-clip-{}-{stamp}.png", std::process::id()));
    let tmp_str = tmp.to_string_lossy().replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         if ([System.Windows.Forms.Clipboard]::ContainsImage()) {{ \
             $img = [System.Windows.Forms.Clipboard]::GetImage(); \
             if ($img -ne $null) {{ $img.Save('{tmp_str}', [System.Drawing.Imaging.ImageFormat]::Png); $img.Dispose(); Write-Output 'OK' }} \
         }}"
    );
    let out = Command::new("powershell.exe")
        .creation_flags(0x0800_0000)
        .args(["-NoProfile", "-STA", "-Command", &script])
        .output()
        .ok()?;
    if !out.status.success() || !String::from_utf8_lossy(&out.stdout).contains("OK") {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    let bytes = std::fs::read(&tmp).ok();
    let _ = std::fs::remove_file(&tmp);
    bytes.filter(|b| !b.is_empty())
}

fn write_clipboard_text(text: &str) {
    if text.is_empty() {
        return;
    }
    let owned = text.to_owned();
    std::thread::spawn(move || {
        use std::io::Write;
        if let Ok(mut child) = Command::new("powershell.exe")
            .creation_flags(0x0800_0000)
            .args([
                "-NoProfile",
                "-Command",
                "$input | Out-String -Stream | Set-Clipboard",
            ])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(owned.as_bytes());
            }
            let _ = child.wait();
        }
    });
}

fn set_status_toast(hwnd: HWND, msg: impl Into<String>) {
    let text = msg.into();
    TERM_WINDOWS.with(|map| {
        if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
            st.status_toast = Some((
                std::time::Instant::now() + std::time::Duration::from_secs(3),
                text,
            ));
        }
    });
    unsafe {
        InvalidateRect(hwnd, null(), 0);
    }
}

fn normalized_selection(sel: ((usize, usize), (usize, usize))) -> ((usize, usize), (usize, usize)) {
    let (a, b) = sel;
    if a.0 < b.0 || (a.0 == b.0 && a.1 <= b.1) {
        (a, b)
    } else {
        (b, a)
    }
}

fn cell_in_selection(
    abs_row: usize,
    col: usize,
    sel: Option<((usize, usize), (usize, usize))>,
) -> bool {
    let Some(sel) = sel else {
        return false;
    };
    let (start, end) = normalized_selection(sel);
    if abs_row < start.0 || abs_row > end.0 {
        return false;
    }
    if start.0 == end.0 {
        col >= start.1 && col <= end.1
    } else if abs_row == start.0 {
        col >= start.1
    } else if abs_row == end.0 {
        col <= end.1
    } else {
        true
    }
}

fn extract_selected_text(snap: &TerminalSnapshot, sel: ((usize, usize), (usize, usize))) -> String {
    let (start, end) = normalized_selection(sel);
    let mut lines_out = Vec::new();
    for abs_row in start.0..=end.0 {
        let Some(row) = snap.lines.get(abs_row) else {
            continue;
        };
        let mut line = String::new();
        for (col, width, slice, _) in row.cell_entries() {
            if width == 0 {
                continue;
            }
            let in_range = if start.0 == end.0 {
                col >= start.1 && col <= end.1
            } else if abs_row == start.0 {
                col >= start.1
            } else if abs_row == end.0 {
                col <= end.1
            } else {
                true
            };
            if in_range {
                line.push_str(if slice.is_empty() { " " } else { slice });
            }
        }
        lines_out.push(line.trim_end_matches(' ').to_owned());
    }
    lines_out.join("\n")
}

fn link_at_cell(snap: &TerminalSnapshot, abs_row: usize, col: usize) -> Option<String> {
    let row = snap.lines.get(abs_row)?;
    if let Some(uri) = row
        .styles
        .iter()
        .rev()
        .find(|s| s.column <= col)
        .and_then(|s| s.hyperlink.as_deref())
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
    {
        return Some(uri.to_owned());
    }
    let mut text = String::new();
    let mut target_byte = 0usize;
    for (c, width, slice, _) in row.cell_entries() {
        if width == 0 {
            continue;
        }
        if c <= col {
            target_byte = text.len();
        }
        text.push_str(if slice.is_empty() { " " } else { slice });
    }
    for scheme in ["https://", "http://"] {
        let mut from = 0usize;
        while let Some(rel) = text[from..].find(scheme) {
            let start = from + rel;
            let end = text[start..]
                .find(|ch: char| ch.is_whitespace() || matches!(ch, '"' | '\'' | '<' | '>' | '`'))
                .map_or(text.len(), |d| start + d);
            let url = text[start..end].trim_end_matches(|ch: char| {
                matches!(ch, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']')
            });
            if target_byte >= start && target_byte < start + url.len() {
                return Some(url.to_owned());
            }
            from = end;
        }
    }
    None
}

fn pixel_to_abs_cell(hwnd: HWND, px: i32, py: i32) -> Option<(usize, usize)> {
    let mut rc: RECT = unsafe { zeroed() };
    unsafe {
        GetClientRect(hwnd, &mut rc);
    }
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let (cw, ch, scale) = measure_cell(hwnd);
    let vp = viewport_rect(w, h, scale);
    if !vp.contains(px, py) {
        return None;
    }
    let inner_pad = dip_to_px(INNER_PAD_DIP, scale);
    let gx = vp.x + inner_pad;
    let gy = vp.y + inner_pad;
    let vis_col = ((px - gx).max(0) / cw) as usize;
    let vis_row = ((py - gy).max(0) / ch) as usize;
    TERM_WINDOWS.with(|map| {
        let borrow = map.borrow();
        let st = borrow.get(&(hwnd as isize))?;
        let view = st.view.lock().ok()?;
        let snap = view.snapshot()?;
        let clamped_scroll = st.scroll_offset.min(snap.max_scroll_offset());
        let start = snap.history.saturating_sub(clamped_scroll);
        let abs_row = (start + vis_row).min(snap.lines.len().saturating_sub(1));
        let col = vis_col.min(snap.cols.saturating_sub(1));
        Some((abs_row, col))
    })
}

fn copy_selection_to_clipboard(hwnd: HWND) -> bool {
    let text = TERM_WINDOWS.with(|map| {
        let borrow = map.borrow();
        let st = borrow.get(&(hwnd as isize))?;
        let sel = st.selection?;
        if sel.0 == sel.1 {
            return None;
        }
        let view = st.view.lock().ok()?;
        let snap = view.snapshot()?;
        let t = extract_selected_text(snap, sel);
        if t.is_empty() { None } else { Some(t) }
    });
    if let Some(t) = text {
        write_clipboard_text(&t);
        set_status_toast(hwnd, "選択テキストをコピーしました");
        return true;
    }
    false
}

fn update_ime_position(hwnd: HWND) {
    let mut rc: RECT = unsafe { zeroed() };
    unsafe {
        GetClientRect(hwnd, &mut rc);
    }
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let (cw, ch, scale) = measure_cell(hwnd);
    let vp = viewport_rect(w, h, scale);
    let inner_pad = dip_to_px(INNER_PAD_DIP, scale);
    let (c_col, c_row) = TERM_WINDOWS.with(|map| {
        map.borrow()
            .get(&(hwnd as isize))
            .and_then(|st| st.view.lock().ok()?.snapshot().map(|s| s.cursor_pos))
            .unwrap_or((0, 0))
    });
    let pt = POINT {
        x: vp.x + inner_pad + (c_col as i32) * cw,
        y: vp.y + inner_pad + (c_row as i32) * ch,
    };
    unsafe {
        let himc = ImmGetContext(hwnd);
        if !himc.is_null() {
            let cf = CompositionForm {
                dw_style: CFS_POINT,
                pt_current_pos: pt,
                rc_area: RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
            };
            ImmSetCompositionWindow(himc, &cf);
            ImmReleaseContext(hwnd, himc);
        }
    }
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

    let subtitle_base = if title_hint.trim().is_empty() {
        format!("ペイン {}", &pane_id.to_string()[..8])
    } else {
        title_hint.trim().to_owned()
    };
    let win_title = format!("Sodashitsu 端末 - {subtitle_base}");

    let hwnd = unsafe {
        let hinst = GetModuleHandleW(null());
        let cls = wide(TERM_CLASS);
        let title_w = wide(&win_title);

        let mut wa: RECT = zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut wa as *mut RECT).cast(), 0);
        let default_w = 920i32;
        let default_h = 600i32;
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
            WS_POPUP | WS_VISIBLE | WS_CLIPCHILDREN | WS_MINIMIZEBOX | WS_MAXIMIZEBOX,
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
        crate::windows_native_ui::apply_sodashitsu_window_icon(hwnd);

        // Re-scale initial window size cleanly for HiDPI monitors (e.g. 150% / 200%).
        let scale = dpi_scale(hwnd);
        if (scale - 1.0).abs() > 0.05 {
            let scaled_w = dip_to_px(900, scale).min((wa.right - wa.left - 40).max(640));
            let scaled_h = dip_to_px(580, scale).min((wa.bottom - wa.top - 40).max(420));
            let sx = wa.left + ((wa.right - wa.left) - scaled_w).max(0) / 2;
            let sy = wa.top + ((wa.bottom - wa.top) - scaled_h).max(0) / 2;
            SetWindowPos(hwnd, null_mut(), sx, sy, scaled_w, scaled_h, 0);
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
                server_url: server_url.clone(),
                subtitle_base,
                view: Arc::clone(&view),
                cmd_tx,
                stop_tx: Some(stop_tx),
                scroll_offset: 0,
                last_cols: 0,
                last_rows: 0,
                quit_on_destroy,
                high_surrogate: None,
                maximized: false,
                restore_rect: None,
                hover: None,
                header_hits: Vec::new(),
                scrollbar_track: None,
                scrollbar_thumb: None,
                scrollbar_drag: None,
                selection: None,
                selecting: false,
                status_toast: None,
                search_open: false,
                search_query: String::new(),
                search_not_found: false,
                search_last_pos: None,
                copy_mode: false,
                copy_cursor: (0, 0),
                copy_anchor: None,
                prefix_armed: false,
                image_cache: HashMap::new(),
            },
        );
    });

    unsafe {
        DragAcceptFiles(hwnd, 1);
    }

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

/// Trigger immediate repaint on all open terminal windows (e.g. when user changes theme in Settings).
pub fn repaint_all_terminal_windows() {
    TERM_WINDOWS.with(|map| {
        for st in map.borrow().values() {
            unsafe {
                InvalidateRect(st.hwnd, null(), 0);
            }
        }
    });
}

fn viewport_rect(win_w: i32, win_h: i32, scale: f32) -> PxRect {
    let header_h = dip_to_px(HEADER_H_DIP, scale);
    let footer_h = dip_to_px(FOOTER_H_DIP, scale);
    let pad = dip_to_px(OUTER_PAD_DIP, scale);
    PxRect {
        x: pad,
        y: header_h + dip_to_px(6, scale),
        w: (win_w - pad * 2).max(40),
        h: (win_h - header_h - footer_h - dip_to_px(12, scale)).max(40),
    }
}

fn measure_cell(hwnd: HWND) -> (i32, i32, f32) {
    let scale = dpi_scale(hwnd);
    let font_px = dip_to_px(BASE_FONT_DIP, scale).max(10);
    unsafe {
        let hdc = GetDC(hwnd);
        let font = create_mono_font(font_px, false);
        let old = SelectObject(hdc, font);
        let mut tm: TEXTMETRICW = zeroed();
        GetTextMetricsW(hdc, &mut tm);
        SelectObject(hdc, old);
        DeleteObject(font);
        ReleaseDC(hwnd, hdc);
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
    if client_w < 80 || client_h < 80 {
        return;
    }

    let (cw, ch, scale) = measure_cell(hwnd);
    let vp = viewport_rect(client_w, client_h, scale);
    let inner_pad = dip_to_px(INNER_PAD_DIP, scale);
    let sb_w = dip_to_px(SCROLLBAR_W_DIP + 4, scale);
    let usable_w = (vp.w - inner_pad * 2 - sb_w).max(cw * 2);
    let usable_h = (vp.h - inner_pad * 2).max(ch);
    let cols = ((usable_w / cw) as u16).clamp(terminal_panel::MIN_COLS, terminal_panel::MAX_COLS);
    let rows = ((usable_h / ch) as u16).clamp(terminal_panel::MIN_ROWS, terminal_panel::MAX_ROWS);

    let new_title = TERM_WINDOWS.with(|map| {
        if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize))
            && (st.last_cols != cols || st.last_rows != rows)
        {
            st.last_cols = cols;
            st.last_rows = rows;
            let req = ResizeRequest::clamped(
                cols,
                rows,
                usable_w.min(u16::MAX as i32) as u16,
                usable_h.min(u16::MAX as i32) as u16,
            );
            let _ = st.cmd_tx.try_send(TermCommand::Resize(req));
            return Some(format!(
                "Sodashitsu 端末 - {} ({cols}x{rows})",
                st.subtitle_base
            ));
        }
        None
    });
    if let Some(title) = new_title {
        let tw = wide(&title);
        unsafe {
            SetWindowTextW(hwnd, tw.as_ptr());
        }
    }
}

fn toggle_maximize(hwnd: HWND) {
    let mut wa: RECT = unsafe { zeroed() };
    let mut cur: RECT = unsafe { zeroed() };
    unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut wa as *mut RECT).cast(), 0);
        GetWindowRect(hwnd, &mut cur);
    }
    let target_pos: Option<(i32, i32, i32, i32)> = TERM_WINDOWS.with(|map| {
        let mut borrow = map.borrow_mut();
        let st = borrow.get_mut(&(hwnd as isize))?;
        if st.maximized {
            st.maximized = false;
            st.restore_rect.take().map(|rr| {
                (
                    rr.left,
                    rr.top,
                    (rr.right - rr.left).max(400),
                    (rr.bottom - rr.top).max(300),
                )
            })
        } else {
            st.restore_rect = Some(cur);
            st.maximized = true;
            Some((
                wa.left,
                wa.top,
                (wa.right - wa.left).max(640),
                (wa.bottom - wa.top).max(420),
            ))
        }
    });
    if let Some((x, y, w, h)) = target_pos {
        unsafe {
            SetWindowPos(hwnd, null_mut(), x, y, w, h, 0);
        }
    }
    sync_terminal_size(hwnd);
    unsafe {
        InvalidateRect(hwnd, null(), 0);
    }
}

unsafe fn draw_rounded_box(
    dc: *mut core::ffi::c_void,
    r: PxRect,
    radius: i32,
    fill: [u8; 3],
    stroke: [u8; 3],
) {
    let brush = unsafe { CreateSolidBrush(colorref(fill)) };
    let pen = unsafe { CreatePen(PS_SOLID as i32, 1, colorref(stroke)) };
    let old_b = unsafe { SelectObject(dc, brush) };
    let old_p = unsafe { SelectObject(dc, pen) };
    unsafe {
        RoundRect(dc, r.x, r.y, r.x + r.w, r.y + r.h, radius * 2, radius * 2);
        SelectObject(dc, old_b);
        SelectObject(dc, old_p);
        DeleteObject(brush);
        DeleteObject(pen);
    }
}

unsafe fn draw_ui_text(
    dc: *mut core::ffi::c_void,
    font: *mut core::ffi::c_void,
    color: [u8; 3],
    r: PxRect,
    text: &str,
    flags: u32,
) {
    let old_f = unsafe { SelectObject(dc, font) };
    unsafe {
        SetTextColor(dc, colorref(color));
        let wtext = wide(text);
        let mut wr = r.to_win_rect();
        DrawTextW(
            dc,
            wtext.as_ptr(),
            (wtext.len().saturating_sub(1)) as i32,
            &mut wr,
            flags,
        );
        SelectObject(dc, old_f);
    }
}

fn run_terminal_search(hwnd: HWND, dir: i32) {
    TERM_WINDOWS.with(|map| {
        let mut borrow = map.borrow_mut();
        let Some(st) = borrow.get_mut(&(hwnd as isize)) else {
            return;
        };
        let query = st.search_query.to_lowercase();
        if query.is_empty() {
            st.search_not_found = false;
            return;
        }
        let Ok(view) = st.view.lock() else {
            return;
        };
        let Some(snap) = view.snapshot() else {
            return;
        };
        let total = snap.lines.len();
        if total == 0 {
            st.search_not_found = true;
            return;
        }
        let start_row = st
            .search_last_pos
            .map(|(r, _)| r.min(total - 1))
            .unwrap_or(if dir >= 0 { 0 } else { total - 1 });
        for step in 0..total {
            let row_idx = if dir >= 0 {
                (start_row + step) % total
            } else {
                (start_row + total - (step % total)) % total
            };
            let plain = snap.lines[row_idx].plain_text().to_lowercase();
            let char_cols: Vec<(usize, usize)> = plain
                .char_indices()
                .enumerate()
                .map(|(ci, (bi, _))| (bi, ci))
                .collect();
            let found_byte = if step == 0
                && let Some((_, last_col)) = st.search_last_pos
            {
                if dir >= 0 {
                    let from_byte = char_cols
                        .get(last_col + 1)
                        .map(|(b, _)| *b)
                        .unwrap_or(plain.len());
                    plain
                        .get(from_byte..)
                        .and_then(|s| s.find(&query).map(|off| from_byte + off))
                } else {
                    let end_byte = char_cols.get(last_col).map(|(b, _)| *b).unwrap_or(0);
                    plain.get(..end_byte).and_then(|s| s.rfind(&query))
                }
            } else if dir >= 0 {
                plain.find(&query)
            } else {
                plain.rfind(&query)
            };
            if let Some(byte_pos) = found_byte {
                let col_start = plain[..byte_pos].chars().count();
                let q_chars = st.search_query.chars().count().max(1);
                let col_end = col_start.saturating_add(q_chars - 1);
                st.search_last_pos = Some((row_idx, col_start));
                st.search_not_found = false;
                st.selection = Some(((row_idx, col_start), (row_idx, col_end)));
                st.copy_cursor = (row_idx, col_start);
                // Scroll so row_idx is centered in viewport
                let target_top = row_idx.saturating_sub(snap.rows / 2);
                let new_scroll = snap
                    .history
                    .saturating_sub(target_top)
                    .min(snap.max_scroll_offset());
                st.scroll_offset = new_scroll;
                return;
            }
        }
        st.search_not_found = true;
    });
    unsafe {
        InvalidateRect(hwnd, null(), 0);
    }
}

fn update_copy_mode_selection(st: &mut TerminalWinState) {
    let Ok(view) = st.view.lock() else {
        return;
    };
    let Some(snap) = view.snapshot() else {
        return;
    };
    let max_row = snap.lines.len().saturating_sub(1);
    let max_col = snap.cols.saturating_sub(1);
    st.copy_cursor.0 = st.copy_cursor.0.min(max_row);
    st.copy_cursor.1 = st.copy_cursor.1.min(max_col);
    let clamped_scroll = st.scroll_offset.min(snap.max_scroll_offset());
    let vp_top = snap.history.saturating_sub(clamped_scroll);
    let vp_bot = vp_top + snap.rows.saturating_sub(1);
    if st.copy_cursor.0 < vp_top {
        st.scroll_offset = snap
            .history
            .saturating_sub(st.copy_cursor.0)
            .min(snap.max_scroll_offset());
    } else if st.copy_cursor.0 > vp_bot {
        let new_top = st.copy_cursor.0.saturating_sub(snap.rows.saturating_sub(1));
        st.scroll_offset = snap
            .history
            .saturating_sub(new_top)
            .min(snap.max_scroll_offset());
    }
    if let Some(anc) = st.copy_anchor {
        st.selection = Some((anc, st.copy_cursor));
    } else {
        st.selection = Some((st.copy_cursor, st.copy_cursor));
    }
}

fn paint_terminal(hwnd: HWND) {
    let theme: TerminalChromeTheme = current_terminal_chrome_theme();
    let (view, scroll_offset, subtitle_base, cols, rows, maximized, hover, selection, toast) =
        TERM_WINDOWS.with(|map| {
            let borrow = map.borrow();
            if let Some(st) = borrow.get(&(hwnd as isize)) {
                let v = st
                    .view
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or(View::Connecting);
                let active_toast = st.status_toast.as_ref().and_then(|(until, msg)| {
                    if std::time::Instant::now() < *until {
                        Some(msg.clone())
                    } else {
                        None
                    }
                });
                (
                    v,
                    st.scroll_offset,
                    st.subtitle_base.clone(),
                    st.last_cols,
                    st.last_rows,
                    st.maximized,
                    st.hover,
                    st.selection,
                    active_toast,
                )
            } else {
                (
                    View::Connecting,
                    0,
                    String::new(),
                    0,
                    0,
                    false,
                    None,
                    None,
                    None,
                )
            }
        });

    let mut new_hits: Vec<(PxRect, HeaderAction)> = Vec::new();
    let mut new_sb_track: Option<PxRect> = None;
    let mut new_sb_thumb: Option<PxRect> = None;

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
        let header_h = dip_to_px(HEADER_H_DIP, scale);
        let footer_h = dip_to_px(FOOTER_H_DIP, scale);
        let outer_pad = dip_to_px(OUTER_PAD_DIP, scale);
        let inner_pad = dip_to_px(INNER_PAD_DIP, scale);

        let font_title = create_ui_font(dip_to_px(14, scale), true);
        let font_sub = create_ui_font(dip_to_px(11, scale), false);
        let font_btn = create_ui_font(dip_to_px(12, scale), true);
        let font_mono_px = dip_to_px(BASE_FONT_DIP, scale).max(10);
        let font_normal = create_mono_font(font_mono_px, false);
        let font_bold = create_mono_font(font_mono_px, true);

        let old_font = SelectObject(mem_dc, font_normal);
        let mut tm: TEXTMETRICW = zeroed();
        GetTextMetricsW(mem_dc, &mut tm);
        let cw = tm.tmAveCharWidth.max(6);
        let ch = (tm.tmHeight + tm.tmExternalLeading + 2).max(12);
        SetBkMode(mem_dc, TRANSPARENT as i32);

        // 1. Outer window frame background (matching Settings / Tools / Bubble)
        let bg_brush = CreateSolidBrush(colorref(theme.bg));
        FillRect(mem_dc, &rc, bg_brush);
        DeleteObject(bg_brush);

        // 2. Header band (`theme.muted_surface`) + bottom divider (`theme.line`)
        let header_rc = RECT {
            left: 1,
            top: 1,
            right: w - 1,
            bottom: header_h,
        };
        let hdr_brush = CreateSolidBrush(colorref(theme.muted_surface));
        FillRect(mem_dc, &header_rc, hdr_brush);
        DeleteObject(hdr_brush);

        let line_pen = CreatePen(PS_SOLID as i32, 1, colorref(theme.line));
        let old_pen = SelectObject(mem_dc, line_pen);
        MoveToEx(mem_dc, 1, header_h, null_mut());
        LineTo(mem_dc, w - 1, header_h);
        SelectObject(mem_dc, old_pen);
        DeleteObject(line_pen);

        // 3. Sodashitsu accent badge on the left of header
        let badge_sz = dip_to_px(28, scale);
        let badge_r = PxRect {
            x: outer_pad + dip_to_px(2, scale),
            y: (header_h - badge_sz) / 2,
            w: badge_sz,
            h: badge_sz,
        };
        draw_rounded_box(
            mem_dc,
            badge_r,
            dip_to_px(7, scale),
            theme.strong_surface,
            theme.gold,
        );
        draw_ui_text(
            mem_dc,
            font_btn,
            theme.gold,
            badge_r,
            ">_",
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        // 4. Right-side header buttons (Close, Maximize, OpenBrowser, Paste)
        let btn_h = dip_to_px(26, scale);
        let btn_y = (header_h - btn_h) / 2;
        let btn_gap = dip_to_px(6, scale);
        let sq_w = dip_to_px(28, scale);
        let lbl_w = dip_to_px(56, scale);
        let btn_rad = dip_to_px(6, scale);

        let mut rx = w - outer_pad;

        // Close button (×)
        rx -= sq_w;
        let close_r = PxRect {
            x: rx,
            y: btn_y,
            w: sq_w,
            h: btn_h,
        };
        let close_bg = if hover == Some(HeaderAction::Close) {
            theme.close_hover
        } else {
            theme.surface
        };
        draw_rounded_box(mem_dc, close_r, btn_rad, close_bg, theme.line);
        draw_ui_text(
            mem_dc,
            font_btn,
            theme.fg,
            close_r,
            "×",
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        new_hits.push((close_r, HeaderAction::Close));

        // Maximize / Restore button (□ / ❐)
        rx -= btn_gap + sq_w;
        let max_r = PxRect {
            x: rx,
            y: btn_y,
            w: sq_w,
            h: btn_h,
        };
        let max_bg = if hover == Some(HeaderAction::Maximize) {
            theme.strong_surface
        } else {
            theme.surface
        };
        draw_rounded_box(mem_dc, max_r, btn_rad, max_bg, theme.line);
        draw_ui_text(
            mem_dc,
            font_btn,
            theme.fg,
            max_r,
            if maximized { "❐" } else { "□" },
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        new_hits.push((max_r, HeaderAction::Maximize));

        // Open in browser button (操舵室)
        rx -= btn_gap + lbl_w;
        let web_r = PxRect {
            x: rx,
            y: btn_y,
            w: lbl_w,
            h: btn_h,
        };
        let web_bg = if hover == Some(HeaderAction::OpenBrowser) {
            theme.strong_surface
        } else {
            theme.surface
        };
        draw_rounded_box(mem_dc, web_r, btn_rad, web_bg, theme.line);
        draw_ui_text(
            mem_dc,
            font_sub,
            theme.fg,
            web_r,
            "操舵室",
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        new_hits.push((web_r, HeaderAction::OpenBrowser));

        // Paste button (貼付)
        rx -= btn_gap + dip_to_px(46, scale);
        let paste_r = PxRect {
            x: rx,
            y: btn_y,
            w: dip_to_px(46, scale),
            h: btn_h,
        };
        let paste_bg = if hover == Some(HeaderAction::Paste) {
            theme.strong_surface
        } else {
            theme.surface
        };
        draw_rounded_box(mem_dc, paste_r, btn_rad, paste_bg, theme.line);
        draw_ui_text(
            mem_dc,
            font_sub,
            theme.fg,
            paste_r,
            "貼付",
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        new_hits.push((paste_r, HeaderAction::Paste));

        // 5. Title + live status dot + subtitle
        let title_x = badge_r.x + badge_r.w + dip_to_px(10, scale);
        let title_max_w = (rx - btn_gap - title_x).max(60);

        let (dot_color, status_label) = match &view {
            View::Connected(_) => ([0x4E, 0xD1, 0x8F], "接続中"),
            View::Connecting => (theme.gold, "接続試行中..."),
            View::Exited { .. } => (theme.gold, "終了"),
            View::StaleRun => ([0xFF, 0x7B, 0x72], "終了/切替済み"),
            View::AuthorizationRequired => ([0xFF, 0x7B, 0x72], "認証エラー"),
            View::Disconnected(_) => ([0xFF, 0x7B, 0x72], "切断"),
        };

        let title_row = PxRect {
            x: title_x,
            y: dip_to_px(6, scale),
            w: title_max_w,
            h: dip_to_px(19, scale),
        };
        draw_ui_text(
            mem_dc,
            font_title,
            theme.fg,
            title_row,
            "Sodashitsu 端末",
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );

        let dot_sz = dip_to_px(8, scale);
        let dot_r = PxRect {
            x: title_x,
            y: dip_to_px(29, scale),
            w: dot_sz,
            h: dot_sz,
        };
        draw_rounded_box(mem_dc, dot_r, dot_sz / 2, dot_color, dot_color);

        let sub_text = if cols > 0 && rows > 0 {
            format!("{subtitle_base}  ·  {cols}x{rows}  ·  {status_label}")
        } else {
            format!("{subtitle_base}  ·  {status_label}")
        };
        let sub_row = PxRect {
            x: title_x + dot_sz + dip_to_px(6, scale),
            y: dip_to_px(25, scale),
            w: (title_max_w - dot_sz - dip_to_px(6, scale)).max(40),
            h: dip_to_px(16, scale),
        };
        draw_ui_text(
            mem_dc,
            font_sub,
            theme.border,
            sub_row,
            &sub_text,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );

        // 6. Terminal viewport card (matching Settings / Tools inner card style)
        let vp = viewport_rect(w, h, scale);
        let term_bg = view
            .snapshot()
            .map(|s| s.host_palette.background)
            .unwrap_or([0x0d, 0x11, 0x17]);
        draw_rounded_box(mem_dc, vp, dip_to_px(8, scale), term_bg, theme.line);

        let grid_x = vp.x + inner_pad;
        let grid_y = vp.y + inner_pad;

        if let Some(snap) = view.snapshot() {
            let decoded_images: HashMap<String, Arc<DecodedImage>> =
                if let Some(gfx) = &snap.graphics {
                    TERM_WINDOWS.with(|map| {
                        let mut borrow = map.borrow_mut();
                        let Some(st) = borrow.get_mut(&(hwnd as isize)) else {
                            return HashMap::new();
                        };
                        st.image_cache.retain(|k, _| gfx.assets.contains_key(k));
                        for (id, asset) in &gfx.assets {
                            let needs_decode = st
                                .image_cache
                                .get(id)
                                .is_none_or(|d| d.data_b64_len != asset.data_b64.len());
                            if needs_decode && let Some(dec) = decode_png_to_bgra(&asset.data_b64) {
                                st.image_cache.insert(id.clone(), Arc::new(dec));
                            }
                        }
                        st.image_cache.clone()
                    })
                } else {
                    HashMap::new()
                };
            draw_snapshot(
                mem_dc,
                snap,
                scroll_offset,
                selection,
                &decoded_images,
                grid_x,
                grid_y,
                cw,
                ch,
                font_normal,
                font_bold,
            );

            // Interactive scrollbar on the right edge of the viewport card
            let max_scroll = snap.max_scroll_offset();
            if max_scroll > 0 {
                let sb_w = dip_to_px(SCROLLBAR_W_DIP, scale).max(6);
                let track = PxRect {
                    x: vp.x + vp.w - sb_w - dip_to_px(4, scale),
                    y: vp.y + dip_to_px(6, scale),
                    w: sb_w,
                    h: (vp.h - dip_to_px(12, scale)).max(24),
                };
                draw_rounded_box(mem_dc, track, sb_w / 2, theme.muted_surface, theme.line);
                let total_lines = (max_scroll + snap.rows).max(1) as f32;
                let thumb_h = ((snap.rows as f32 / total_lines) * (track.h as f32))
                    .round()
                    .clamp(dip_to_px(24, scale) as f32, track.h as f32)
                    as i32;
                let travel = (track.h - thumb_h).max(1);
                // scroll_offset == 0 is at the bottom of the track; max_scroll is at the top.
                let frac_from_top =
                    1.0 - (scroll_offset.min(max_scroll) as f32 / max_scroll as f32);
                let thumb_y = track.y + ((frac_from_top * travel as f32).round() as i32);
                let thumb = PxRect {
                    x: track.x + 1,
                    y: thumb_y,
                    w: (track.w - 2).max(4),
                    h: thumb_h,
                };
                draw_rounded_box(mem_dc, thumb, thumb.w / 2, theme.gold, theme.gold);
                new_sb_track = Some(track);
                new_sb_thumb = Some(thumb);
            }
        }

        // 7. Status banner overlay inside viewport when not live-connected
        match &view {
            View::Connecting => {
                draw_vp_banner(
                    mem_dc,
                    vp,
                    inner_pad,
                    ch,
                    font_btn,
                    theme.surface,
                    theme.gold,
                    "端末セッションへ接続中...",
                );
            }
            View::Exited { code, .. } => {
                let msg = match code {
                    Some(c) => format!("プロセスは終了しました (exit code: {c})"),
                    None => "プロセスは終了しました".to_owned(),
                };
                draw_vp_banner(
                    mem_dc,
                    vp,
                    inner_pad,
                    ch,
                    font_btn,
                    [0x3a, 0x24, 0x14],
                    theme.gold,
                    &msg,
                );
            }
            View::StaleRun => {
                draw_vp_banner(
                    mem_dc,
                    vp,
                    inner_pad,
                    ch,
                    font_btn,
                    [0x3b, 0x1d, 0x1e],
                    [0xff, 0x7b, 0x72],
                    "対象のペインは終了しているか、別の実行へ切り替わりました。",
                );
            }
            View::AuthorizationRequired => {
                draw_vp_banner(
                    mem_dc,
                    vp,
                    inner_pad,
                    ch,
                    font_btn,
                    [0x3b, 0x1d, 0x1e],
                    [0xff, 0x7b, 0x72],
                    "認証が必要です（SODA_SESSION を確認してください）。",
                );
            }
            View::Disconnected(msg) => {
                draw_vp_banner(
                    mem_dc,
                    vp,
                    inner_pad,
                    ch,
                    font_btn,
                    [0x3b, 0x1d, 0x1e],
                    [0xff, 0x7b, 0x72],
                    &format!("切断されました: {msg}"),
                );
            }
            View::Connected(_) => {}
        }

        // 7b. Copy-mode or Search-bar overlay inside viewport
        let overlay_text = TERM_WINDOWS.with(|map| {
            let borrow = map.borrow();
            let st = borrow.get(&(hwnd as isize))?;
            if st.search_open {
                let nf = if st.search_not_found {
                    " [一致なし]"
                } else {
                    ""
                };
                Some((
                    true,
                    format!(
                        "🔍 検索: {}|{nf}    (Enter:次 / Shift+Enter:前 / Esc:閉)",
                        st.search_query
                    ),
                ))
            } else if st.copy_mode {
                let mode_str = if st.copy_anchor.is_some() {
                    "選択中"
                } else {
                    "移動中"
                };
                Some((
                    false,
                    format!(
                        "COPY MODE  行{} 列{} ({mode_str})  hjkl/矢印:移動 · v/Space:選択 · /:検索 · y/Enter:コピー · Esc/q:終了",
                        st.copy_cursor.0 + 1,
                        st.copy_cursor.1 + 1
                    ),
                ))
            } else {
                None
            }
        });
        if let Some((is_search, banner_txt)) = overlay_text {
            draw_vp_banner(
                mem_dc,
                vp,
                inner_pad,
                ch,
                font_btn,
                if is_search {
                    theme.strong_surface
                } else {
                    theme.surface
                },
                theme.gold,
                &banner_txt,
            );
        }

        // 8. Footer status bar (`theme.muted_surface`) + top divider
        let footer_y = h - footer_h;
        let footer_rc = RECT {
            left: 1,
            top: footer_y,
            right: w - 1,
            bottom: h - 1,
        };
        let ftr_brush = CreateSolidBrush(colorref(theme.muted_surface));
        FillRect(mem_dc, &footer_rc, ftr_brush);
        DeleteObject(ftr_brush);

        let f_pen = CreatePen(PS_SOLID as i32, 1, colorref(theme.line));
        let old_p2 = SelectObject(mem_dc, f_pen);
        MoveToEx(mem_dc, 1, footer_y, null_mut());
        LineTo(mem_dc, w - 1, footer_y);
        SelectObject(mem_dc, old_p2);
        DeleteObject(f_pen);

        let left_footer = if let Some(msg) = toast {
            msg
        } else if scroll_offset > 0 {
            format!("↑ スクロールバック: {scroll_offset}行（ホイール下で最新へ）")
        } else {
            format!("ネイティブ端末 · {status_label}")
        };
        draw_ui_text(
            mem_dc,
            font_sub,
            if scroll_offset > 0 {
                theme.gold
            } else {
                theme.border
            },
            PxRect {
                x: outer_pad,
                y: footer_y,
                w: (w / 2).max(120),
                h: footer_h,
            },
            &left_footer,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        draw_ui_text(
            mem_dc,
            font_sub,
            theme.border,
            PxRect {
                x: w / 2,
                y: footer_y,
                w: (w / 2 - outer_pad).max(120),
                h: footer_h,
            },
            "ドラッグ:選択コピー · Ctrl+クリック:リンク · D&D:ファイル · 貼付:テキスト/画像",
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );

        // 9. Crisp 1px outer theme border (matching Bubble / Settings / Tools)
        let border_pen = CreatePen(PS_SOLID as i32, 1, colorref(theme.border));
        let old_bp = SelectObject(mem_dc, border_pen);
        MoveToEx(mem_dc, 0, 0, null_mut());
        LineTo(mem_dc, w - 1, 0);
        LineTo(mem_dc, w - 1, h - 1);
        LineTo(mem_dc, 0, h - 1);
        LineTo(mem_dc, 0, 0);
        SelectObject(mem_dc, old_bp);
        DeleteObject(border_pen);

        BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);

        SelectObject(mem_dc, old_font);
        DeleteObject(font_title);
        DeleteObject(font_sub);
        DeleteObject(font_btn);
        DeleteObject(font_normal);
        DeleteObject(font_bold);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(mem_bmp);
        DeleteDC(mem_dc);
        EndPaint(hwnd, &ps);
    }

    TERM_WINDOWS.with(|map| {
        if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
            st.header_hits = new_hits;
            st.scrollbar_track = new_sb_track;
            st.scrollbar_thumb = new_sb_thumb;
        }
    });
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_vp_banner(
    dc: *mut core::ffi::c_void,
    vp: PxRect,
    pad: i32,
    ch: i32,
    font: *mut core::ffi::c_void,
    bg: [u8; 3],
    fg: [u8; 3],
    text: &str,
) {
    let r = PxRect {
        x: vp.x + 1,
        y: vp.y + 1,
        w: (vp.w - 2).max(20),
        h: ch + pad,
    };
    let brush = unsafe { CreateSolidBrush(colorref(bg)) };
    let wr = r.to_win_rect();
    unsafe {
        FillRect(dc, &wr, brush);
        DeleteObject(brush);
        draw_ui_text(
            dc,
            font,
            fg,
            PxRect {
                x: r.x + pad,
                y: r.y,
                w: (r.w - pad * 2).max(20),
                h: r.h,
            },
            text,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_snapshot(
    dc: *mut core::ffi::c_void,
    snap: &TerminalSnapshot,
    scroll_offset: usize,
    selection: Option<((usize, usize), (usize, usize))>,
    images: &HashMap<String, Arc<DecodedImage>>,
    origin_x: i32,
    origin_y: i32,
    cw: i32,
    ch: i32,
    font_normal: *mut core::ffi::c_void,
    font_bold: *mut core::ffi::c_void,
) {
    let default_bg = snap.host_palette.background;
    let clamped_scroll = scroll_offset.min(snap.max_scroll_offset());
    let start_abs = snap.history.saturating_sub(clamped_scroll);
    let visible = snap.visible_lines(scroll_offset);
    let mut is_bold = false;

    for (row_idx, row) in visible.iter().enumerate() {
        let abs_row = start_abs + row_idx;
        let y = origin_y + (row_idx as i32) * ch;
        for (col, width, slice, style) in row.cell_entries() {
            if width == 0 {
                continue;
            }
            let x = origin_x + (col as i32) * cw;
            let cell_w = cw * i32::from(width.max(1));

            let mut fg = snap.resolve_color(style.foreground);
            let mut bg = snap.resolve_color(style.background);
            if style.inverse {
                std::mem::swap(&mut fg, &mut bg);
            }
            if cell_in_selection(abs_row, col, selection) {
                bg = [0x3B, 0x59, 0x88];
                fg = [0xFF, 0xFF, 0xFF];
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

    // Draw inline image tiles (Kitty / Sixel / iTerm2) over their cell spans
    if let Some(gfx) = &snap.graphics {
        unsafe {
            SetStretchBltMode(dc, HALFTONE as i32);
        }
        for row_idx in 0..visible.len() {
            let abs_row = start_abs + row_idx;
            let Some(key) = snap.line_keys.get(abs_row) else {
                continue;
            };
            let Some(spans) = gfx.rows.get(key) else {
                continue;
            };
            let dst_y = origin_y + (row_idx as i32) * ch;
            for span in spans {
                let (Some(asset), Some(img)) =
                    (gfx.assets.get(&span.image), images.get(&span.image))
                else {
                    continue;
                };
                if asset.cols == 0 || asset.rows == 0 || img.width == 0 || img.height == 0 {
                    continue;
                }
                let src_x = ((span.x as u64 * img.width as u64) / asset.cols as u64) as i32;
                let src_w =
                    (((span.length as u64 * img.width as u64) / asset.cols as u64).max(1)) as i32;
                let src_y_top = ((span.y as u64 * img.height as u64) / asset.rows as u64) as i32;
                let src_h = ((img.height as u64 / asset.rows as u64).max(1)) as i32;
                let src_y_dib = (img.height as i32 - src_y_top - src_h).max(0);
                let dst_x = origin_x + (span.column as i32) * cw;
                let dst_w = (span.length as i32) * cw;
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: img.width as i32,
                        biHeight: -(img.height as i32),
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB,
                        biSizeImage: 0,
                        biXPelsPerMeter: 0,
                        biYPelsPerMeter: 0,
                        biClrUsed: 0,
                        biClrImportant: 0,
                    },
                    bmiColors: [unsafe { zeroed() }],
                };
                unsafe {
                    StretchDIBits(
                        dc,
                        dst_x,
                        dst_y,
                        dst_w,
                        ch,
                        src_x,
                        src_y_dib,
                        src_w.min(img.width as i32 - src_x).max(1),
                        src_h.min(img.height as i32 - src_y_top).max(1),
                        img.bgra.as_ptr().cast(),
                        &bmi,
                        DIB_RGB_COLORS,
                        SRCCOPY,
                    );
                }
            }
        }
    }

    // Draw cursor when viewing live bottom screen
    if scroll_offset == 0 && snap.cursor.visible && snap.cursor.shape != CursorShape::Hidden {
        let (c_col, c_row) = snap.cursor_pos;
        if c_row < snap.rows && c_col < snap.cols {
            let x = origin_x + (c_col as i32) * cw;
            let y = origin_y + (c_row as i32) * ch;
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
    let cmd_tx_and_modes = TERM_WINDOWS.with(|map| {
        map.borrow().get(&(hwnd as isize)).map(|st| {
            let modes = st.view.lock().map(|v| v.input_modes()).unwrap_or_default();
            (st.cmd_tx.clone(), modes)
        })
    });
    let Some((cmd_tx, modes)) = cmd_tx_and_modes else {
        return;
    };
    // Prefer clipboard text first (instant native CF_UNICODETEXT); only fall back to image upload
    // when clipboard contains no text.
    if let Some(text) = read_clipboard_text() {
        let bytes = encode_paste(&text, modes.bracketed_paste);
        if !bytes.is_empty() {
            TERM_WINDOWS.with(|map| {
                if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                    st.scroll_offset = 0;
                    st.selection = None;
                }
            });
            let _ = cmd_tx.try_send(TermCommand::Input(bytes));
            unsafe {
                InvalidateRect(hwnd, null(), 0);
            }
        }
        return;
    }
    let hwnd_raw = hwnd as usize;
    std::thread::spawn(move || {
        if let Some(png_bytes) = read_clipboard_image_png() {
            let _ = cmd_tx.blocking_send(TermCommand::UploadClipboardImage(png_bytes));
            unsafe {
                PostMessageW(hwnd_raw as HWND, WM_APP_TERM_UPDATE, 0, 0);
            }
        }
    });
}

fn send_image_paste_or_fallback(hwnd: HWND, fallback: Vec<u8>) {
    let cmd_tx = TERM_WINDOWS.with(|map| {
        map.borrow()
            .get(&(hwnd as isize))
            .map(|st| st.cmd_tx.clone())
    });
    let Some(cmd_tx) = cmd_tx else {
        return;
    };
    let hwnd_raw = hwnd as usize;
    std::thread::spawn(move || {
        if let Some(png_bytes) = read_clipboard_image_png() {
            let _ = cmd_tx.blocking_send(TermCommand::UploadClipboardImage(png_bytes));
            unsafe {
                PostMessageW(hwnd_raw as HWND, WM_APP_TERM_UPDATE, 0, 0);
            }
        } else if !fallback.is_empty() {
            let _ = cmd_tx.blocking_send(TermCommand::Input(fallback));
        }
    });
}

fn handle_dropped_files(hwnd: HWND, hdrop: HDROP) {
    let mut paths = Vec::new();
    unsafe {
        let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, null_mut(), 0).min(8);
        for i in 0..count {
            let len = DragQueryFileW(hdrop, i, null_mut(), 0);
            if len > 0 && len < 4096 {
                let mut buf = vec![0u16; (len + 1) as usize];
                let copied = DragQueryFileW(hdrop, i, buf.as_mut_ptr(), len + 1);
                if copied > 0 {
                    paths.push(String::from_utf16_lossy(&buf[..copied as usize]));
                }
            }
        }
        DragFinish(hdrop);
    }
    if paths.is_empty() {
        return;
    }
    let cmd_tx = TERM_WINDOWS.with(|map| {
        map.borrow()
            .get(&(hwnd as isize))
            .map(|st| st.cmd_tx.clone())
    });
    let Some(cmd_tx) = cmd_tx else {
        return;
    };
    set_status_toast(
        hwnd,
        format!("ドロップされたファイル {} 件を送信中...", paths.len()),
    );
    std::thread::spawn(move || {
        for p in paths {
            let path = std::path::Path::new(&p);
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if let Ok(bytes) = std::fs::read(path)
                && bytes.len() <= 16 * 1024 * 1024
            {
                let _ = cmd_tx.blocking_send(TermCommand::UploadDroppedFile {
                    name: name.to_owned(),
                    bytes,
                });
            }
        }
    });
}

fn scroll_from_thumb_y(track: PxRect, thumb_h: i32, thumb_top: i32, max_scroll: usize) -> usize {
    if max_scroll == 0 {
        return 0;
    }
    let travel = (track.h - thumb_h).max(1) as f32;
    let frac_from_top = ((thumb_top - track.y) as f32 / travel).clamp(0.0, 1.0);
    (((1.0 - frac_from_top) * max_scroll as f32).round() as usize).min(max_scroll)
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
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: (lparam & 0xFFFF) as i16 as i32,
                y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
            };
            unsafe {
                ScreenToClient(hwnd, &mut pt);
            }
            let mut rc: RECT = unsafe { zeroed() };
            unsafe {
                GetClientRect(hwnd, &mut rc);
            }
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;
            let scale = dpi_scale(hwnd);
            let edge = dip_to_px(RESIZE_EDGE_DIP, scale);
            let header_h = dip_to_px(HEADER_H_DIP, scale);

            let (maximized, on_button) = TERM_WINDOWS.with(|map| {
                let borrow = map.borrow();
                if let Some(st) = borrow.get(&(hwnd as isize)) {
                    let hit = st.header_hits.iter().any(|(r, _)| r.contains(pt.x, pt.y));
                    (st.maximized, hit)
                } else {
                    (false, false)
                }
            });

            if !maximized {
                let left = pt.x < edge;
                let right = pt.x >= w - edge;
                let top = pt.y < edge;
                let bottom = pt.y >= h - edge;
                if top && left {
                    return HTTOPLEFT as LRESULT;
                }
                if top && right {
                    return HTTOPRIGHT as LRESULT;
                }
                if bottom && left {
                    return HTBOTTOMLEFT as LRESULT;
                }
                if bottom && right {
                    return HTBOTTOMRIGHT as LRESULT;
                }
                if left {
                    return HTLEFT as LRESULT;
                }
                if right {
                    return HTRIGHT as LRESULT;
                }
                if top {
                    return HTTOP as LRESULT;
                }
                if bottom {
                    return HTBOTTOM as LRESULT;
                }
            }
            if pt.y < header_h && !on_button {
                return HTCAPTION as LRESULT;
            }
            HTCLIENT as LRESULT
        }
        WM_NCLBUTTONDBLCLK => {
            if wparam as u32 == HTCAPTION {
                toggle_maximize(hwnd);
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_LBUTTONDBLCLK => {
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let scale = dpi_scale(hwnd);
            if y < dip_to_px(HEADER_H_DIP, scale) {
                toggle_maximize(hwnd);
                return 0;
            }
            0
        }
        WM_DROPFILES => {
            handle_dropped_files(hwnd, wparam as HDROP);
            0
        }
        WM_IME_STARTCOMPOSITION => {
            update_ime_position(hwnd);
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_MOUSEMOVE => {
            let px = (lparam & 0xFFFF) as i16 as i32;
            let py = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let is_selecting = TERM_WINDOWS.with(|map| {
                map.borrow()
                    .get(&(hwnd as isize))
                    .is_some_and(|st| st.selecting)
            });
            if is_selecting {
                if let Some(cell) = pixel_to_abs_cell(hwnd, px, py) {
                    let changed = TERM_WINDOWS.with(|map| {
                        if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize))
                            && let Some((anchor, prev)) = st.selection
                            && prev != cell
                        {
                            st.selection = Some((anchor, cell));
                            return true;
                        }
                        false
                    });
                    if changed {
                        unsafe {
                            InvalidateRect(hwnd, null(), 0);
                        }
                    }
                }
                return 0;
            }
            let mut changed = false;
            TERM_WINDOWS.with(|map| {
                if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                    if let Some(drag) = st.scrollbar_drag
                        && let (Some(track), Some(thumb)) = (st.scrollbar_track, st.scrollbar_thumb)
                    {
                        let max_scroll = st
                            .view
                            .lock()
                            .ok()
                            .and_then(|v| v.snapshot().map(|s| s.max_scroll_offset()))
                            .unwrap_or(0);
                        let new_top = py - drag.grab_offset_y;
                        let next = scroll_from_thumb_y(track, thumb.h, new_top, max_scroll);
                        if next != st.scroll_offset {
                            st.scroll_offset = next;
                            changed = true;
                        }
                        return;
                    }
                    let next_hover = st
                        .header_hits
                        .iter()
                        .find(|(r, _)| r.contains(px, py))
                        .map(|(_, a)| *a);
                    if next_hover != st.hover {
                        st.hover = next_hover;
                        changed = true;
                    }
                }
            });
            if changed {
                unsafe {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let px = (lparam & 0xFFFF) as i16 as i32;
            let py = ((lparam >> 16) & 0xFFFF) as i16 as i32;

            // Check scrollbar click / thumb drag first
            let sb_handled = TERM_WINDOWS.with(|map| {
                if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize))
                    && let (Some(track), Some(thumb)) = (st.scrollbar_track, st.scrollbar_thumb)
                    && track.contains(px, py)
                {
                    let max_scroll = st
                        .view
                        .lock()
                        .ok()
                        .and_then(|v| v.snapshot().map(|s| s.max_scroll_offset()))
                        .unwrap_or(0);
                    let grab = if thumb.contains(px, py) {
                        py - thumb.y
                    } else {
                        let next =
                            scroll_from_thumb_y(track, thumb.h, py - thumb.h / 2, max_scroll);
                        st.scroll_offset = next;
                        thumb.h / 2
                    };
                    st.scrollbar_drag = Some(ScrollbarDrag {
                        grab_offset_y: grab,
                    });
                    return true;
                }
                false
            });
            if sb_handled {
                unsafe {
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                }
                return 0;
            }

            // Check header buttons
            let action = TERM_WINDOWS.with(|map| {
                map.borrow().get(&(hwnd as isize)).and_then(|st| {
                    st.header_hits
                        .iter()
                        .find(|(r, _)| r.contains(px, py))
                        .map(|(_, a)| *a)
                })
            });
            if let Some(act) = action {
                match act {
                    HeaderAction::Paste => send_paste_to_terminal(hwnd),
                    HeaderAction::OpenBrowser => {
                        let url = TERM_WINDOWS.with(|map| {
                            map.borrow()
                                .get(&(hwnd as isize))
                                .map(|st| st.server_url.clone())
                        });
                        if let Some(u) = url {
                            open_url_in_browser(&u);
                        }
                    }
                    HeaderAction::Maximize => toggle_maximize(hwnd),
                    HeaderAction::Close => unsafe {
                        DestroyWindow(hwnd);
                    },
                }
                return 0;
            }

            // Viewport click: Ctrl+Click opens hyperlink/URL, otherwise starts drag selection.
            if let Some((abs_row, col)) = pixel_to_abs_cell(hwnd, px, py) {
                let mods = current_modifiers();
                if mods.ctrl {
                    let link = TERM_WINDOWS.with(|map| {
                        let borrow = map.borrow();
                        let st = borrow.get(&(hwnd as isize))?;
                        let view = st.view.lock().ok()?;
                        let snap = view.snapshot()?;
                        link_at_cell(snap, abs_row, col)
                    });
                    if let Some(url) = link {
                        set_status_toast(hwnd, format!("リンクを開いています: {url}"));
                        open_url_in_browser(&url);
                        return 0;
                    }
                }
                TERM_WINDOWS.with(|map| {
                    if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                        st.selection = Some(((abs_row, col), (abs_row, col)));
                        st.selecting = true;
                    }
                });
                unsafe {
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_LBUTTONUP => {
            let (was_sb, was_sel) = TERM_WINDOWS.with(|map| {
                if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                    let sb = st.scrollbar_drag.take().is_some();
                    let sel = st.selecting;
                    st.selecting = false;
                    (sb, sel)
                } else {
                    (false, false)
                }
            });
            if was_sb || was_sel {
                unsafe {
                    ReleaseCapture();
                }
            }
            if was_sel {
                if !copy_selection_to_clipboard(hwnd) {
                    TERM_WINDOWS.with(|map| {
                        if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                            st.selection = None;
                        }
                    });
                    unsafe {
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
            }
            0
        }
        WM_CAPTURECHANGED => {
            TERM_WINDOWS.with(|map| {
                if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                    st.scrollbar_drag = None;
                    st.selecting = false;
                }
            });
            0
        }
        WM_SIZE | WM_DPICHANGED => {
            // Enforce minimum readable window dimensions
            let mut wr: RECT = unsafe { zeroed() };
            unsafe {
                GetWindowRect(hwnd, &mut wr);
            }
            let scale = dpi_scale(hwnd);
            let min_w = dip_to_px(MIN_WIN_W_DIP, scale);
            let min_h = dip_to_px(MIN_WIN_H_DIP, scale);
            let cur_w = wr.right - wr.left;
            let cur_h = wr.bottom - wr.top;
            if cur_w < min_w || cur_h < min_h {
                unsafe {
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        wr.left,
                        wr.top,
                        cur_w.max(min_w),
                        cur_h.max(min_h),
                        0,
                    );
                }
            }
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

            // Ctrl+Shift+F => open/close terminal search bar
            if mods.ctrl && mods.shift && vk == b'F' as u16 {
                TERM_WINDOWS.with(|map| {
                    if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                        st.search_open = !st.search_open;
                        st.search_not_found = false;
                        if !st.search_open {
                            st.search_last_pos = None;
                        }
                    }
                });
                unsafe {
                    InvalidateRect(hwnd, null(), 0);
                }
                return 0;
            }
            // Unified prefix + '[' (Ctrl+B or Ctrl+G followed by '[') => enter keyboard copy mode
            let was_prefix = TERM_WINDOWS.with(|map| {
                map.borrow()
                    .get(&(hwnd as isize))
                    .is_some_and(|st| st.prefix_armed)
            });
            if was_prefix {
                TERM_WINDOWS.with(|map| {
                    if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                        st.prefix_armed = false;
                    }
                });
                if !mods.ctrl && !mods.alt && vk == 0xDB
                /* VK_OEM_4 '[' */
                {
                    TERM_WINDOWS.with(|map| {
                        if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                            st.copy_mode = true;
                            st.copy_anchor = None;
                            if let Ok(v) = st.view.lock()
                                && let Some(s) = v.snapshot()
                            {
                                st.copy_cursor = (
                                    (s.history + s.cursor_pos.1)
                                        .min(s.lines.len().saturating_sub(1)),
                                    s.cursor_pos.0.min(s.cols.saturating_sub(1)),
                                );
                            }
                            update_copy_mode_selection(st);
                        }
                    });
                    unsafe {
                        InvalidateRect(hwnd, null(), 0);
                    }
                    return 0;
                }
            } else if mods.ctrl
                && !mods.shift
                && !mods.alt
                && (vk == b'B' as u16 || vk == b'G' as u16)
            {
                TERM_WINDOWS.with(|map| {
                    if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                        st.prefix_armed = true;
                    }
                });
                set_status_toast(hwnd, "Prefix 待機中（[ でコピーモード / 再押下で通常送信）");
                return 0;
            }

            // When search bar is open, handle Enter / Backspace / Esc locally
            let search_active = TERM_WINDOWS.with(|map| {
                map.borrow()
                    .get(&(hwnd as isize))
                    .is_some_and(|st| st.search_open)
            });
            if search_active {
                match vk {
                    VK_ESCAPE => {
                        TERM_WINDOWS.with(|map| {
                            if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                                st.search_open = false;
                                st.search_not_found = false;
                            }
                        });
                        unsafe {
                            InvalidateRect(hwnd, null(), 0);
                        }
                        return 0;
                    }
                    VK_RETURN => {
                        run_terminal_search(hwnd, if mods.shift { -1 } else { 1 });
                        return 0;
                    }
                    VK_BACK => {
                        TERM_WINDOWS.with(|map| {
                            if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                                st.search_query.pop();
                                st.search_last_pos = None;
                                st.search_not_found = false;
                            }
                        });
                        run_terminal_search(hwnd, 1);
                        return 0;
                    }
                    _ => return 0,
                }
            }

            // When keyboard copy mode is active, handle navigation / selection / copy locally
            let copy_active = TERM_WINDOWS.with(|map| {
                map.borrow()
                    .get(&(hwnd as isize))
                    .is_some_and(|st| st.copy_mode)
            });
            if copy_active {
                let mut should_copy_exit = false;
                let mut open_search = false;
                let mut search_dir: Option<i32> = None;
                TERM_WINDOWS.with(|map| {
                    if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                        let page = st.last_rows.saturating_sub(2).max(1) as usize;
                        let max_row = st
                            .view
                            .lock()
                            .ok()
                            .and_then(|v| v.snapshot().map(|s| s.lines.len().saturating_sub(1)))
                            .unwrap_or(0);
                        let max_col = st.last_cols.saturating_sub(1) as usize;
                        match vk {
                            VK_ESCAPE | 0x51 /* Q */ => {
                                st.copy_mode = false;
                                st.copy_anchor = None;
                                st.selection = None;
                            }
                            VK_LEFT | 0x48 /* H */ => {
                                st.copy_cursor.1 = st.copy_cursor.1.saturating_sub(1);
                                update_copy_mode_selection(st);
                            }
                            VK_RIGHT | 0x4C /* L */ => {
                                st.copy_cursor.1 = (st.copy_cursor.1 + 1).min(max_col);
                                update_copy_mode_selection(st);
                            }
                            VK_UP | 0x4B /* K */ => {
                                st.copy_cursor.0 = st.copy_cursor.0.saturating_sub(1);
                                update_copy_mode_selection(st);
                            }
                            VK_DOWN | 0x4A /* J */ => {
                                st.copy_cursor.0 = (st.copy_cursor.0 + 1).min(max_row);
                                update_copy_mode_selection(st);
                            }
                            VK_HOME | 0x30 /* 0 */ => {
                                st.copy_cursor.1 = 0;
                                update_copy_mode_selection(st);
                            }
                            VK_END => {
                                st.copy_cursor.1 = max_col;
                                update_copy_mode_selection(st);
                            }
                            VK_PRIOR => {
                                st.copy_cursor.0 = st.copy_cursor.0.saturating_sub(page);
                                update_copy_mode_selection(st);
                            }
                            VK_NEXT => {
                                st.copy_cursor.0 = (st.copy_cursor.0 + page).min(max_row);
                                update_copy_mode_selection(st);
                            }
                            0x47 /* G */ => {
                                st.copy_cursor.0 = if mods.shift { max_row } else { 0 };
                                st.copy_cursor.1 = 0;
                                update_copy_mode_selection(st);
                            }
                            0x56 /* V */ | 0x20 /* Space */ => {
                                st.copy_anchor = if st.copy_anchor.is_some() {
                                    None
                                } else {
                                    Some(st.copy_cursor)
                                };
                                update_copy_mode_selection(st);
                            }
                            0xBF /* / */ => {
                                open_search = true;
                            }
                            0x4E /* N */ => {
                                search_dir = Some(if mods.shift { -1 } else { 1 });
                            }
                            0x59 /* Y */ | VK_RETURN => {
                                should_copy_exit = true;
                            }
                            _ => {}
                        }
                    }
                });
                if open_search {
                    TERM_WINDOWS.with(|map| {
                        if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                            st.search_open = true;
                            st.search_not_found = false;
                        }
                    });
                } else if let Some(d) = search_dir {
                    run_terminal_search(hwnd, d);
                } else if should_copy_exit {
                    let _ = copy_selection_to_clipboard(hwnd);
                    TERM_WINDOWS.with(|map| {
                        if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                            st.copy_mode = false;
                            st.copy_anchor = None;
                            st.selection = None;
                        }
                    });
                }
                unsafe {
                    InvalidateRect(hwnd, null(), 0);
                }
                return 0;
            }

            // Ctrl+Shift+C => copy active selection
            if mods.ctrl && mods.shift && vk == b'C' as u16 {
                let _ = copy_selection_to_clipboard(hwnd);
                return 0;
            }
            // Ctrl+Shift+V or Ctrl+V => paste text or image from clipboard
            if mods.ctrl && !mods.alt && vk == b'V' as u16 {
                send_paste_to_terminal(hwnd);
                return 0;
            }
            // Alt+V => paste clipboard image (or pass through ESC+'v' when no image)
            if mods.alt && !mods.ctrl && !mods.shift && vk == b'V' as u16 {
                send_image_paste_or_fallback(hwnd, b"\x1bv".to_vec());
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
                let (search_open, copy_mode) = TERM_WINDOWS.with(|map| {
                    map.borrow()
                        .get(&(hwnd as isize))
                        .map(|st| (st.search_open, st.copy_mode))
                        .unwrap_or((false, false))
                });
                if search_open {
                    TERM_WINDOWS.with(|map| {
                        if let Some(st) = map.borrow_mut().get_mut(&(hwnd as isize)) {
                            st.search_query.push(ch);
                            st.search_last_pos = None;
                            st.search_not_found = false;
                        }
                    });
                    run_terminal_search(hwnd, 1);
                    return 0;
                }
                if copy_mode {
                    return 0;
                }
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
                DestroyWindow(hwnd);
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
