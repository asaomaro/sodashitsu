//! Windows 11 native one-shot screen capture window (`soda-desktop-screenshot`).

use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, PartialEq, Eq)]
enum CliAction {
    Help,
    Run { save_path: Option<PathBuf> },
}

fn usage() -> &'static str {
    "Usage: soda-desktop-screenshot [--save-path <PATH>]\n\
     \n\
     Options:\n\
       --save-path <PATH>  Save PNG to the given path without opening a modal file dialog\n\
                           (existing files are never overwritten)\n\
       -h, --help          Show this help text and exit\n"
}

fn parse_args<I, S>(args: I) -> Result<CliAction, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut iter = args.into_iter().map(Into::into);
    let mut save_path = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(CliAction::Help),
            "--save-path" => {
                let value = iter
                    .next()
                    .filter(|v| !v.is_empty())
                    .ok_or_else(|| "missing value for --save-path".to_string())?;
                save_path = Some(PathBuf::from(value));
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(CliAction::Run { save_path })
}

fn main() -> ExitCode {
    match parse_args(std::env::args().skip(1)) {
        Ok(CliAction::Help) => {
            print!("{}", usage());
            ExitCode::SUCCESS
        }
        Ok(CliAction::Run { save_path }) => run_platform(save_path),
        Err(message) => {
            eprintln!("soda-desktop-screenshot: {message}");
            ExitCode::from(2)
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn run_platform(_save_path: Option<PathBuf>) -> ExitCode {
    eprintln!("soda-desktop-screenshot is supported only on Windows and macOS");
    ExitCode::from(2)
}

#[cfg(target_os = "macos")]
fn run_platform(save_path: Option<PathBuf>) -> ExitCode {
    match macos::run(save_path) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("soda-desktop-screenshot: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::fs::{self, OpenOptions};
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    const MAX_PNG_BYTES: usize = 8 * 1024 * 1024;
    const MAX_DIMENSION: u32 = 8192;

    struct TempGuard(PathBuf);
    impl Drop for TempGuard {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    pub fn run(save_path: Option<PathBuf>) -> Result<(), String> {
        let target =
            save_path.ok_or_else(|| "macOS CLI capture requires --save-path <PATH>".to_owned())?;
        if !target.is_absolute() {
            return Err("save path must be absolute".to_owned());
        }
        if target.exists() {
            return Err(format!(
                "refusing to overwrite existing file: {}",
                target.display()
            ));
        }
        let bin = Path::new("/usr/sbin/screencapture");
        if !bin.is_file() {
            return Err("/usr/sbin/screencapture is not available".to_owned());
        }

        static SEQ: AtomicU64 = AtomicU64::new(0);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = std::env::temp_dir().join(format!(
            "soda-cap-macos-{}-{nonce}-{seq}.png",
            std::process::id()
        ));
        let _guard = TempGuard(tmp.clone());

        let out = Command::new(bin)
            .args(["-x", "-t", "png"])
            .arg(&tmp)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| format!("failed to launch screencapture: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!(
                "screencapture failed ({}): {}",
                out.status,
                err.trim()
            ));
        }
        let bytes = fs::read(&tmp).map_err(|e| {
            format!("failed to read captured PNG (check Screen Recording permission): {e}")
        })?;
        if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
            return Err("captured file is not a valid PNG".to_owned());
        }
        if bytes.len() > MAX_PNG_BYTES {
            return Err(format!(
                "captured PNG exceeds {} bytes limit",
                MAX_PNG_BYTES
            ));
        }
        let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
            return Err(format!(
                "captured PNG dimensions {width}x{height} out of bounds"
            ));
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&target)
            .map_err(|e| format!("refusing to overwrite or write target: {e}"))?;
        file.write_all(&bytes)
            .map_err(|e| format!("failed to write PNG: {e}"))?;
        Ok(())
    }
}

#[cfg(target_os = "windows")]
fn run_platform(save_path: Option<PathBuf>) -> ExitCode {
    match windows::run(save_path) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("soda-desktop-screenshot: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use std::cell::RefCell;
    use std::ffi::OsStr;
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;
    use std::ptr::{null, null_mut};
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, Instant};

    use sodashitsu_desktop_assistant::screenshot::{
        Error as CaptureError, Pixels, VirtualChoice, VirtualMonitor, VirtualRect, bgra_to_rgba,
        encode_png, write_png_new,
    };
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, COLOR_WINDOW, CreateCompatibleBitmap,
        CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, EnumDisplayMonitors, GetDC,
        GetDIBits, GetMonitorInfoW, HDC, HMONITOR, InvalidateRect, MONITORINFOEXW, ReleaseDC,
        SRCCOPY, SelectObject, StretchDIBits,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BS_PUSHBUTTON, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW,
        DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetClientRect, GetMessageW,
        GetSystemMetrics, GetWindowLongPtrW, IDC_ARROW, LB_ADDSTRING, LB_GETCURSEL,
        LB_RESETCONTENT, LB_SETCURSEL, LBS_NOTIFY, LoadCursorW, MSG, PostQuitMessage,
        RegisterClassW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN, SW_HIDE, SW_SHOW, SendMessageW, SetWindowDisplayAffinity,
        SetWindowLongPtrW, SetWindowTextW, ShowWindow, TranslateMessage, WDA_EXCLUDEFROMCAPTURE,
        WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_PAINT, WNDCLASSW, WS_BORDER, WS_CHILD,
        WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
    };
    use windows_sys::core::BOOL;

    const IDC_LIST: usize = 101;
    const IDC_REFRESH: usize = 102;
    const IDC_CAPTURE: usize = 103;
    const IDC_SAVE: usize = 104;
    const IDC_CLOSE: usize = 105;
    const IDC_STATUS: usize = 106;
    const MONITORINFOF_PRIMARY: u32 = 1;

    fn wide(text: &str) -> Vec<u16> {
        OsStr::new(text).encode_wide().chain(Some(0)).collect()
    }

    #[derive(Clone, Debug)]
    struct MonitorEntry {
        monitor: VirtualMonitor<String>,
        primary: bool,
    }

    struct CapturedImage {
        width: u32,
        height: u32,
        bgra: Vec<u8>,
        png: Arc<Vec<u8>>,
    }

    struct AppState {
        save_path: Option<PathBuf>,
        affinity_excluded: bool,
        list_hwnd: HWND,
        status_hwnd: HWND,
        generation: u64,
        listed_at: Instant,
        monitors: Vec<MonitorEntry>,
        choice_used: bool,
        captured: Option<CapturedImage>,
        capture_count: usize,
    }

    impl AppState {
        fn set_status(&self, msg: &str) {
            let text = wide(msg);
            unsafe {
                SetWindowTextW(self.status_hwnd, text.as_ptr());
            }
        }

        fn refresh_monitors(&mut self) {
            self.generation = self.generation.saturating_add(1);
            self.listed_at = Instant::now();
            self.choice_used = false;
            self.monitors = enumerate_monitors();
            unsafe {
                SendMessageW(self.list_hwnd, LB_RESETCONTENT, 0, 0);
                for entry in &self.monitors {
                    let tag = if entry.primary { " (主)" } else { "" };
                    let label = format!(
                        "{}{} {}x{} ({},{})",
                        entry.monitor.identity,
                        tag,
                        entry.monitor.rect.width,
                        entry.monitor.rect.height,
                        entry.monitor.rect.left,
                        entry.monitor.rect.top
                    );
                    let w = wide(&label);
                    SendMessageW(self.list_hwnd, LB_ADDSTRING, 0, w.as_ptr() as LPARAM);
                }
                if !self.monitors.is_empty() {
                    SendMessageW(self.list_hwnd, LB_SETCURSEL, 0, 0);
                }
            }
            self.set_status(&format!(
                "モニター {} 件を表示中（未取得）",
                self.monitors.len()
            ));
        }

        fn prepare_capture(
            &self,
        ) -> Result<(VirtualMonitor<String>, u64, Instant, bool), &'static str> {
            if self.choice_used {
                return Err("同じ選択からは一度だけ取得できます");
            }
            let idx = unsafe { SendMessageW(self.list_hwnd, LB_GETCURSEL, 0, 0) };
            if idx < 0 || (idx as usize) >= self.monitors.len() {
                return Err("モニターを選択してください");
            }
            Ok((
                self.monitors[idx as usize].monitor.clone(),
                self.generation,
                self.listed_at,
                !self.affinity_excluded,
            ))
        }

        fn finish_capture(&mut self, hwnd: HWND, result: Result<CapturedImage, CaptureError>) {
            match result {
                Ok(img) => {
                    self.choice_used = true;
                    self.capture_count += 1;
                    let summary = format!(
                        "取得完了: {}x{} / PNG {} bytes（回数 {}）",
                        img.width,
                        img.height,
                        img.png.len(),
                        self.capture_count
                    );
                    self.captured = Some(img);
                    self.set_status(&summary);
                    unsafe {
                        InvalidateRect(hwnd, null(), 1);
                    }
                }
                Err(err) => {
                    let reason = match err {
                        CaptureError::Expired => {
                            "選択の有効期限（30秒）が切れました。一覧を更新してください"
                        }
                        CaptureError::Changed => {
                            "モニター構成が変わりました。一覧を更新してください"
                        }
                        CaptureError::Bounds => "取得サイズの上限を超えています",
                        CaptureError::PngLimit => "PNG サイズ上限（8 MiB）を超えています",
                        CaptureError::Used => "同じ選択からは一度だけ取得できます",
                        _ => "画面取得に失敗しました",
                    };
                    self.set_status(reason);
                }
            }
        }

        fn prepare_save(&self) -> Result<(Arc<Vec<u8>>, Option<PathBuf>), &'static str> {
            let Some(img) = self.captured.as_ref() else {
                return Err("先に「取得」を押してください");
            };
            Ok((Arc::clone(&img.png), self.save_path.clone()))
        }

        fn finish_save(&self, target: Option<PathBuf>, png: &[u8]) {
            let Some(path) = target else {
                self.set_status("保存を取り消しました");
                return;
            };
            match write_png_new(&path, png) {
                Ok(()) => {
                    self.set_status(&format!("保存完了: {} bytes", png.len()));
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                    self.set_status("既存ファイルがあるため上書きしませんでした");
                }
                Err(err) => {
                    self.set_status(&format!("保存に失敗しました: {err}"));
                }
            }
        }
    }

    fn handle_capture_command(cell: &RefCell<AppState>, hwnd: HWND) {
        let prepared = {
            let state = cell.borrow();
            match state.prepare_capture() {
                Ok(v) => v,
                Err(msg) => {
                    state.set_status(msg);
                    return;
                }
            }
        };
        let (selected, generation, listed_at, hide_fallback) = prepared;
        let mut choice = VirtualChoice::new(listed_at, generation, selected.clone());
        let live_monitors = enumerate_monitors();
        let live_match = live_monitors
            .iter()
            .find(|m| m.monitor.identity == selected.identity)
            .map(|m| &m.monitor);
        let desktop = virtual_desktop_rect();

        // No RefCell borrow is held across ShowWindow / GDI capture.
        if hide_fallback {
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
            thread::sleep(Duration::from_millis(80));
        }

        let result = choice.capture((generation, live_match), desktop, Instant::now(), |rect| {
            capture_gdi_rect(rect)
        });

        if hide_fallback {
            unsafe {
                ShowWindow(hwnd, SW_SHOW);
            }
        }

        cell.borrow_mut().finish_capture(hwnd, result);
    }

    fn handle_save_command(cell: &RefCell<AppState>, hwnd: HWND) {
        let (png, preset_path) = {
            let state = cell.borrow();
            match state.prepare_save() {
                Ok(v) => v,
                Err(msg) => {
                    state.set_status(msg);
                    return;
                }
            }
        };
        // No RefCell borrow is held across modal GetSaveFileNameW (which re-enters wnd_proc).
        let target = match preset_path {
            Some(path) => Some(path),
            None => prompt_save_png(hwnd),
        };
        cell.borrow().finish_save(target, &png);
    }

    fn virtual_desktop_rect() -> VirtualRect {
        unsafe {
            VirtualRect {
                left: GetSystemMetrics(SM_XVIRTUALSCREEN),
                top: GetSystemMetrics(SM_YVIRTUALSCREEN),
                width: GetSystemMetrics(SM_CXVIRTUALSCREEN),
                height: GetSystemMetrics(SM_CYVIRTUALSCREEN),
            }
        }
    }

    unsafe extern "system" fn enum_monitor_proc(
        hmonitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let out = unsafe { &mut *(lparam as *mut Vec<MonitorEntry>) };
        let mut info: MONITORINFOEXW = unsafe { zeroed() };
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(hmonitor, &mut info.monitorInfo) } != 0 {
            let end = info
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.szDevice.len());
            let name = String::from_utf16_lossy(&info.szDevice[..end]);
            let rc = info.monitorInfo.rcMonitor;
            out.push(MonitorEntry {
                monitor: VirtualMonitor {
                    identity: name,
                    rect: VirtualRect {
                        left: rc.left,
                        top: rc.top,
                        width: rc.right - rc.left,
                        height: rc.bottom - rc.top,
                    },
                },
                primary: (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0,
            });
        }
        1
    }

    fn enumerate_monitors() -> Vec<MonitorEntry> {
        let mut monitors = Vec::new();
        unsafe {
            EnumDisplayMonitors(
                null_mut(),
                null(),
                Some(enum_monitor_proc),
                (&mut monitors as *mut Vec<MonitorEntry>) as LPARAM,
            );
        }
        monitors
    }

    fn capture_gdi_rect(rect: VirtualRect) -> Result<CapturedImage, CaptureError> {
        let (width, height) = rect.pixels()?;
        let stride = (width as usize)
            .checked_mul(4)
            .ok_or(CaptureError::Pixels)?;
        let total = stride
            .checked_mul(height as usize)
            .ok_or(CaptureError::Pixels)?;
        let mut bgra = vec![0u8; total];

        unsafe {
            let screen_dc = GetDC(null_mut());
            if screen_dc.is_null() {
                return Err(CaptureError::Read);
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_null() {
                ReleaseDC(null_mut(), screen_dc);
                return Err(CaptureError::Read);
            }
            let bitmap = CreateCompatibleBitmap(screen_dc, rect.width, rect.height);
            if bitmap.is_null() {
                DeleteDC(mem_dc);
                ReleaseDC(null_mut(), screen_dc);
                return Err(CaptureError::Read);
            }
            let prev = SelectObject(mem_dc, bitmap);
            let blt_ok = BitBlt(
                mem_dc,
                0,
                0,
                rect.width,
                rect.height,
                screen_dc,
                rect.left,
                rect.top,
                SRCCOPY,
            );
            // Deselect bitmap from mem_dc before calling GetDIBits per Win32 GDI contract.
            SelectObject(mem_dc, prev);
            let mut bmi: BITMAPINFO = zeroed();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: rect.width,
                biHeight: -rect.height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..zeroed()
            };
            let lines = if blt_ok != 0 {
                GetDIBits(
                    mem_dc,
                    bitmap,
                    0,
                    height,
                    bgra.as_mut_ptr() as *mut _,
                    &mut bmi,
                    DIB_RGB_COLORS,
                )
            } else {
                0
            };
            DeleteObject(bitmap);
            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);
            if blt_ok == 0 || lines == 0 {
                return Err(CaptureError::Read);
            }
        }

        let rgba = bgra_to_rgba(&bgra, width, height, stride)?;
        let png = Arc::new(encode_png(Pixels {
            width,
            height,
            stride,
            channels: 4,
            bytes: &rgba,
        })?);
        Ok(CapturedImage {
            width,
            height,
            bgra,
            png,
        })
    }

    fn prompt_save_png(hwnd: HWND) -> Option<PathBuf> {
        let mut buf = vec![0u16; 1024];
        let filter: Vec<u16> = OsStr::new("PNG 画像 (*.png)\0*.png\0\0")
            .encode_wide()
            .collect();
        let def_ext = wide("png");
        let mut ofn: OPENFILENAMEW = unsafe { zeroed() };
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = hwnd;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrDefExt = def_ext.as_ptr();
        ofn.Flags = OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_OVERWRITEPROMPT;
        if unsafe { GetSaveFileNameW(&mut ofn) } == 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        if end == 0 {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..end])))
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let state_ptr =
            unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const RefCell<AppState>;
        match msg {
            WM_COMMAND => {
                if !state_ptr.is_null() {
                    let cell = unsafe { &*state_ptr };
                    let id = wparam & 0xffff;
                    match id {
                        IDC_REFRESH => cell.borrow_mut().refresh_monitors(),
                        IDC_CAPTURE => handle_capture_command(cell, hwnd),
                        IDC_SAVE => handle_save_command(cell, hwnd),
                        IDC_CLOSE => {
                            unsafe { DestroyWindow(hwnd) };
                        }
                        _ => {}
                    }
                }
                0
            }
            WM_PAINT => {
                let res = unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
                if !state_ptr.is_null() {
                    let cell = unsafe { &*state_ptr };
                    if let Ok(state) = cell.try_borrow()
                        && let Some(img) = state.captured.as_ref()
                    {
                        unsafe {
                            let mut rc: RECT = zeroed();
                            GetClientRect(hwnd, &mut rc);
                            let dst_x = 16;
                            let dst_y = 220;
                            let dst_w = (rc.right - rc.left - 32).max(1);
                            let dst_h = (rc.bottom - rc.top - 236).max(1);
                            let hdc = GetDC(hwnd);
                            if !hdc.is_null() {
                                let mut bmi: BITMAPINFO = zeroed();
                                bmi.bmiHeader = BITMAPINFOHEADER {
                                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                                    biWidth: img.width as i32,
                                    biHeight: -(img.height as i32),
                                    biPlanes: 1,
                                    biBitCount: 32,
                                    biCompression: BI_RGB,
                                    ..zeroed()
                                };
                                StretchDIBits(
                                    hdc,
                                    dst_x,
                                    dst_y,
                                    dst_w,
                                    dst_h,
                                    0,
                                    0,
                                    img.width as i32,
                                    img.height as i32,
                                    img.bgra.as_ptr() as *const _,
                                    &bmi,
                                    DIB_RGB_COLORS,
                                    SRCCOPY,
                                );
                                ReleaseDC(hwnd, hdc);
                            }
                        }
                    }
                }
                res
            }
            WM_CLOSE => {
                unsafe { DestroyWindow(hwnd) };
                0
            }
            WM_DESTROY => {
                if !state_ptr.is_null() {
                    unsafe {
                        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                        drop(Box::from_raw(state_ptr as *mut RefCell<AppState>));
                    }
                }
                unsafe { PostQuitMessage(0) };
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    pub fn run(save_path: Option<PathBuf>) -> Result<(), String> {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        let hinstance = unsafe { GetModuleHandleW(null()) };
        let class_name = wide("SodashitsuDesktopScreenshotWindow");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: null_mut(),
            hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
            hbrBackground: (COLOR_WINDOW + 1) as _,
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };
        if unsafe { RegisterClassW(&wc) } == 0 {
            return Err("RegisterClassW failed".to_string());
        }

        let title = wide("画面取得");
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                680,
                520,
                null_mut(),
                null_mut(),
                hinstance,
                null(),
            )
        };
        if hwnd.is_null() {
            return Err("CreateWindowExW failed".to_string());
        }

        let affinity_excluded =
            unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) != 0 };

        let list_cls = wide("LISTBOX");
        let btn_cls = wide("BUTTON");
        let static_cls = wide("STATIC");

        let list_hwnd = unsafe {
            CreateWindowExW(
                0,
                list_cls.as_ptr(),
                null(),
                WS_CHILD | WS_VISIBLE | WS_BORDER | WS_VSCROLL | WS_TABSTOP | LBS_NOTIFY as u32,
                16,
                16,
                630,
                110,
                hwnd,
                IDC_LIST as _,
                hinstance,
                null(),
            )
        };
        for (id, label, x, w) in [
            (IDC_REFRESH, "一覧を更新", 16, 120),
            (IDC_CAPTURE, "取得", 148, 100),
            (IDC_SAVE, "PNGを保存…", 260, 140),
            (IDC_CLOSE, "閉じる", 412, 100),
        ] {
            let text = wide(label);
            unsafe {
                CreateWindowExW(
                    0,
                    btn_cls.as_ptr(),
                    text.as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
                    x,
                    138,
                    w,
                    32,
                    hwnd,
                    id as _,
                    hinstance,
                    null(),
                );
            }
        }
        let status_init = wide("モニター一覧を準備中…");
        let status_hwnd = unsafe {
            CreateWindowExW(
                0,
                static_cls.as_ptr(),
                status_init.as_ptr(),
                WS_CHILD | WS_VISIBLE,
                16,
                182,
                630,
                28,
                hwnd,
                IDC_STATUS as _,
                hinstance,
                null(),
            )
        };

        let mut state = AppState {
            save_path,
            affinity_excluded,
            list_hwnd,
            status_hwnd,
            generation: 0,
            listed_at: Instant::now(),
            monitors: Vec::new(),
            choice_used: false,
            captured: None,
            capture_count: 0,
        };
        state.refresh_monitors();
        let state_ptr = Box::into_raw(Box::new(RefCell::new(state)));
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            ShowWindow(hwnd, SW_SHOW);
        }

        let mut msg: MSG = unsafe { zeroed() };
        loop {
            let ret = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
            if ret <= 0 {
                break;
            }
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_help_default_save_path_and_rejects_invalid() {
        assert_eq!(parse_args(["--help"]), Ok(CliAction::Help));
        assert_eq!(parse_args(["-h"]), Ok(CliAction::Help));
        assert_eq!(
            parse_args(std::iter::empty::<&str>()),
            Ok(CliAction::Run { save_path: None })
        );
        assert_eq!(
            parse_args(["--save-path", "C:\\temp\\out.png"]),
            Ok(CliAction::Run {
                save_path: Some(PathBuf::from("C:\\temp\\out.png"))
            })
        );
        assert!(parse_args(["--save-path"]).is_err());
        assert!(parse_args(["--unknown"]).is_err());
    }
}
