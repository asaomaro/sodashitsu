#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod webview_clipboard;

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
mod common {
    use sodashitsu_management_client::loopback::Loopback;
    use sodashitsu_protocol::pane_invocation::parse_id;
    use std::{ffi::OsString, net::IpAddr};
    use url::{Host, Url};
    use uuid::Uuid;

    pub(super) const USAGE: &str = "Usage: soda-desktop-webview --url http://IP:PORT [--workspace UUID --pane UUID --run UUID]";

    pub(super) struct Launch {
        pub(super) endpoint: Loopback,
        pub(super) target: Option<Target>,
    }

    pub(super) struct Target {
        pub(super) workspace: Uuid,
        pub(super) pane: Uuid,
        pub(super) run: Uuid,
    }

    impl Launch {
        pub(super) fn parse(args: &[OsString]) -> Result<Self, &'static str> {
            let mut url = None;
            let mut workspace = None;
            let mut pane = None;
            let mut run = None;
            let pairs = args.chunks_exact(2);
            if !pairs.remainder().is_empty() {
                return Err(USAGE);
            }
            for pair in pairs {
                let slot = match pair[0].to_str() {
                    Some("--url") => &mut url,
                    Some("--workspace") => &mut workspace,
                    Some("--pane") => &mut pane,
                    Some("--run") => &mut run,
                    _ => return Err(USAGE),
                };
                let value = pair[1].to_str().ok_or(USAGE)?;
                if slot.replace(value).is_some() {
                    return Err(USAGE);
                }
            }
            let endpoint = Loopback::parse(url.ok_or(USAGE)?)
                .map_err(|_| "expected a numeric HTTP loopback address with a port")?;
            let id = |value: &str| parse_id(value).ok_or("expected canonical non-nil target UUIDs");
            let target = match (workspace, pane, run) {
                (None, None, None) => None,
                (Some(workspace), Some(pane), Some(run)) => Some(Target {
                    workspace: id(workspace)?,
                    pane: id(pane)?,
                    run: id(run)?,
                }),
                _ => return Err(USAGE),
            };
            Ok(Self { endpoint, target })
        }

        pub(super) fn location(&self) -> Url {
            let mut location = Url::parse(&format!("http://{}/", self.endpoint.address()))
                .expect("validated numeric loopback URL");
            if let Some(target) = &self.target {
                location.set_fragment(Some(&format!(
                    "soda-native-agent={}&pane={}&run={}",
                    target.workspace, target.pane, target.run,
                )));
            }
            location
        }

        pub(super) fn title(&self) -> &'static str {
            match &self.target {
                Some(_) => "エージェント端末 WebView",
                None => "操舵室 WebView",
            }
        }
    }

    pub(super) fn permits_navigation(
        endpoint: Loopback,
        pinned: Option<&Url>,
        candidate: &str,
    ) -> bool {
        match pinned {
            Some(location) => Url::parse(candidate).is_ok_and(|parsed| parsed == *location),
            None => permits(endpoint, candidate),
        }
    }

    pub(super) fn permits(endpoint: Loopback, candidate: &str) -> bool {
        let Ok(url) = Url::parse(candidate) else {
            return false;
        };
        let address = endpoint.address();
        if url.scheme() != "http"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port_or_known_default() != Some(address.port())
        {
            return false;
        }
        match url.host() {
            Some(Host::Ipv4(ip)) => address.ip() == IpAddr::V4(ip),
            Some(Host::Ipv6(ip)) => address.ip() == IpAddr::V6(ip),
            _ => false,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        const WORKSPACE: &str = "269a3d25-03c5-489b-a0ae-c4473946e59b";
        const PANE: &str = "5b15d403-f80e-4307-b7ab-cc6db37a6678";
        const RUN: &str = "9d73d082-2340-497e-912b-fdf39449ffc0";

        fn launch(args: &[&str]) -> Result<Launch, &'static str> {
            Launch::parse(&args.iter().map(OsString::from).collect::<Vec<_>>())
        }

        #[test]
        fn opens_ordinary_or_agent_view_at_the_same_local_origin() {
            let url = "http://[::1]:4400";
            let ordinary = launch(&["--url", url]).unwrap();
            assert_eq!(ordinary.location().as_str(), format!("{url}/"));
            assert_eq!(ordinary.title(), "操舵室 WebView");
            let agent = launch(&[
                "--workspace",
                WORKSPACE,
                "--run",
                RUN,
                "--url",
                url,
                "--pane",
                PANE,
            ])
            .unwrap();
            assert_eq!(agent.title(), "エージェント端末 WebView");
            let location = agent.location();
            assert_eq!(
                location.as_str(),
                format!("{url}/#soda-native-agent={WORKSPACE}&pane={PANE}&run={RUN}")
            );
            assert!(permits(agent.endpoint, location.as_str()));
            assert!(permits_navigation(
                agent.endpoint,
                Some(&location),
                location.as_str()
            ));
            for candidate in [
                format!("{url}/"),
                format!("{url}/?refresh#soda-native-agent={WORKSPACE}&pane={PANE}&run={RUN}"),
                format!("{url}/#soda-native-agent={WORKSPACE}&pane={RUN}&run={PANE}"),
            ] {
                assert!(!permits_navigation(
                    agent.endpoint,
                    Some(&location),
                    &candidate
                ));
                assert!(permits_navigation(agent.endpoint, None, &candidate));
            }
        }

        #[test]
        fn rejects_partial_duplicate_nonlocal_or_malformed_agent_launches() {
            let url = "http://127.0.0.1:4400";
            for args in [
                vec!["--url", url, "--pane", PANE],
                vec!["--url", url, "--url", url],
                vec!["--url", "http://localhost:4400"],
                vec!["--url", "http://127.0.0.1:4400/#foreign"],
                vec![
                    "--url",
                    url,
                    "--workspace",
                    WORKSPACE,
                    "--pane",
                    PANE,
                    "--run",
                ],
                vec![
                    "--url",
                    url,
                    "--workspace",
                    WORKSPACE,
                    "--pane",
                    PANE,
                    "--run",
                    "00000000-0000-0000-0000-000000000000",
                ],
                vec![
                    "--url",
                    url,
                    "--workspace",
                    WORKSPACE,
                    "--pane",
                    PANE,
                    "--run",
                    "9D73D082-2340-497E-912B-FDF39449FFC0",
                ],
            ] {
                assert!(launch(&args).is_err(), "{args:?}");
            }
        }

        #[test]
        fn permits_only_http_navigation_to_the_exact_numeric_endpoint() {
            let ipv4 = Loopback::parse("http://127.0.0.1:4400").unwrap();
            for path in ["/", "/assets/file?q=1", "/#pane"] {
                assert!(permits(ipv4, &format!("http://127.0.0.1:4400{path}")));
            }
            for url in [
                "http://127.0.0.1:4401/",
                "http://127.0.0.1:44000/",
                "http://127.0.0.2:4400/",
                "http://localhost:4400/",
                "http://account@127.0.0.1:4400/",
                "http://127.0.0.1:4400@127.0.0.2/",
                "https://127.0.0.1:4400/",
                "blob:http://127.0.0.1:4400/id",
                "file:///tmp/example",
                "about:blank",
            ] {
                assert!(!permits(ipv4, url), "{url}");
            }
            let ipv6 = Loopback::parse("http://[::1]:80").unwrap();
            assert!(permits(ipv6, "http://[0:0:0:0:0:0:0:1]/"));
            assert!(!permits(ipv6, "http://127.0.0.1/"));
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::common::{Launch, USAGE, permits_navigation};
    use super::webview_clipboard::{Backend, Clipboard};
    use gtk::prelude::*;
    use std::{process::ExitCode, rc::Rc};
    use webkit2gtk::{InputMethodContextExt, WebViewExt};
    use wry::{
        NewWindowResponse, PermissionResponse, WebViewBuilder, WebViewBuilderExtUnix,
        WebViewExtUnix,
    };

    pub(super) fn run() -> ExitCode {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        if args == ["--help"] {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        let launch = match Launch::parse(&args) {
            Ok(launch) => launch,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::from(2);
            }
        };
        // GTK may consume WAYLAND_SOCKET while opening an inherited connection.
        let socket_fd = std::env::var_os("WAYLAND_SOCKET").is_some();
        if gtk::init().is_err() {
            eprintln!("could not open the Linux desktop display");
            return ExitCode::from(1);
        }
        if display(launch, socket_fd).is_err() {
            eprintln!("could not start the Linux WebView");
            return ExitCode::from(1);
        }
        ExitCode::SUCCESS
    }

    fn display(launch: Launch, socket_fd: bool) -> wry::Result<()> {
        let window = gtk::Window::builder()
            .title(launch.title())
            .default_width(960)
            .default_height(680)
            .build();
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        window.add(&content);
        let location = launch.location();
        let display = window.display();
        let backend = Backend::for_display(display.type_().name(), socket_fd);
        let clipboard =
            backend.map(|backend| Clipboard::new(location.origin().ascii_serialization(), backend));
        let endpoint = launch.endpoint;
        let locked_location = launch.target.as_ref().map(|_| location.clone());
        let view = Rc::new(
            WebViewBuilder::new()
                .with_url(location.as_str())
                .with_incognito(true)
                .with_navigation_handler(move |url| {
                    permits_navigation(endpoint, locked_location.as_ref(), &url)
                })
                .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
                .with_permission_handler(|_| PermissionResponse::Deny)
                .with_devtools(false)
                .build_gtk(&content)?,
        );
        // Let the existing terminal receive the full native composition lifecycle.
        if let Some(input_method) = view.webview().input_method_context() {
            input_method.set_enable_preedit(true);
        }

        let close = gtk::Button::with_label("閉じる");
        close.set_halign(gtk::Align::End);
        let target = window.downgrade();
        close.connect_clicked(move |_| {
            if let Some(window) = target.upgrade() {
                window.close();
            }
        });
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let paste = gtk::Button::with_label("画像を貼り付け");
        paste.set_sensitive(backend.is_some_and(|backend| backend.allows(&display)));
        paste.set_focus_on_click(false);
        paste.set_can_focus(false);
        let mut seat_watch = None;
        if let (Some(backend), Some(clipboard)) = (backend, &clipboard) {
            let paste_clipboard = Rc::downgrade(clipboard);
            let paste_view = Rc::downgrade(&view);
            paste.connect_clicked(move |button| {
                if backend.allows(&button.display())
                    && let (Some(clipboard), Some(view)) =
                        (paste_clipboard.upgrade(), paste_view.upgrade())
                {
                    clipboard.paste(&view);
                }
            });
            if backend == Backend::Wayland {
                let clipboard = Rc::downgrade(clipboard);
                let view = Rc::downgrade(&view);
                let button = paste.downgrade();
                let seat_changed = move |display: &gtk::gdk::Display, _: &gtk::gdk::Seat| {
                    if let (Some(clipboard), Some(view)) = (clipboard.upgrade(), view.upgrade()) {
                        clipboard.cancel(Some(&view));
                    }
                    if let Some(button) = button.upgrade() {
                        button.set_sensitive(backend.allows(display));
                    }
                };
                seat_watch = Some([
                    display.connect_seat_added(seat_changed.clone()),
                    display.connect_seat_removed(seat_changed),
                ]);
            }
        }
        actions.pack_start(&paste, false, false, 0);
        actions.pack_end(&close, false, false, 0);
        content.pack_end(&actions, false, false, 0);
        window.connect_destroy(|_| gtk::main_quit());
        window.show_all();
        gtk::main();
        if let Some(watch) = seat_watch {
            for signal in watch {
                display.disconnect(signal);
            }
        }
        if let Some(clipboard) = clipboard {
            clipboard.cancel(None);
        }
        drop(view);
        Ok(())
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::common::{Launch, USAGE, permits_navigation};
    use raw_window_handle::{
        HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
    };
    use std::{num::NonZeroIsize, path::PathBuf, process::ExitCode, ptr};
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, S_FALSE, S_OK, WPARAM},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, CreateSolidBrush,
            DIB_RGB_COLORS, DeleteObject, GetDC, HBRUSH, ReleaseDC,
        },
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
            LibraryLoader::GetModuleHandleW,
        },
        UI::{
            HiDpi::{
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem,
                SetProcessDpiAwarenessContext,
            },
            WindowsAndMessaging::{
                CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateIconIndirect, CreateWindowExW,
                DefWindowProcW, DestroyIcon, DestroyWindow, DispatchMessageW, GetMessageW, HICON,
                ICON_BIG, ICON_SMALL, ICONINFO, IsWindow, MSG, PostQuitMessage, RegisterClassExW,
                SW_SHOW, SendMessageW, ShowWindow, TranslateMessage, WM_DESTROY, WM_SETICON,
                WNDCLASSEXW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
            },
        },
    };
    use wry::{NewWindowResponse, PermissionKind, PermissionResponse, WebContext, WebViewBuilder};

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: HWND,
            dw_attribute: u32,
            pv_attribute: *const std::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWA_CAPTION_COLOR: u32 = 35;
    const DWMWA_TEXT_COLOR: u32 = 36;

    unsafe fn create_sodashitsu_icon(side: u32) -> HICON {
        let rgba =
            sodashitsu_desktop_assistant::windows_native_ui::render_sodashitsu_icon_rgba(side, 0.0);
        let mut bgra = vec![0u8; rgba.len()];
        for (src, dst) in rgba.chunks_exact(4).zip(bgra.chunks_exact_mut(4)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = src[3];
        }
        let screen_dc = unsafe { GetDC(ptr::null_mut()) };
        if screen_dc.is_null() {
            return ptr::null_mut();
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
            bmiColors: [unsafe { std::mem::zeroed() }],
        };
        let mut bits: *mut std::ffi::c_void = ptr::null_mut();
        let color_bmp = unsafe {
            CreateDIBSection(
                screen_dc,
                &bmi,
                DIB_RGB_COLORS,
                &mut bits,
                ptr::null_mut(),
                0,
            )
        };
        unsafe { ReleaseDC(ptr::null_mut(), screen_dc) };
        if color_bmp.is_null() || bits.is_null() {
            if !color_bmp.is_null() {
                unsafe { DeleteObject(color_bmp as _) };
            }
            return ptr::null_mut();
        }
        unsafe {
            ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len());
        }
        let mask_bmp = unsafe { CreateBitmap(side as i32, side as i32, 1, 1, ptr::null()) };
        let icon = if !mask_bmp.is_null() {
            let info = ICONINFO {
                fIcon: 1,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask_bmp,
                hbmColor: color_bmp,
            };
            let h = unsafe { CreateIconIndirect(&info) };
            unsafe { DeleteObject(mask_bmp as _) };
            h
        } else {
            ptr::null_mut()
        };
        unsafe { DeleteObject(color_bmp as _) };
        icon
    }

    unsafe fn apply_sodashitsu_titlebar_style(hwnd: HWND) {
        let dark: u32 = 1;
        // COLORREF is 0x00BBGGRR:
        // Caption: #161A24 (Sodashitsu dark navy header)
        // Text:    #E8C675 (Sodashitsu gold)
        // Border:  #C4944D (Sodashitsu warm gold accent)
        let caption_color: u32 = 0x0024_1A16;
        let text_color: u32 = 0x0075_C6E8;
        let border_color: u32 = 0x004D_94C4;
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const u32 as *const std::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR,
                &caption_color as *const u32 as *const std::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TEXT_COLOR,
                &text_color as *const u32 as *const std::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                &border_color as *const u32 as *const std::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct ComGuard {
        initialized: bool,
    }

    impl ComGuard {
        fn init_sta() -> Result<Self, &'static str> {
            // SAFETY: Standard Win32 COM STA initialization on the UI thread.
            let hr = unsafe { CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) };
            if hr == S_OK || hr == S_FALSE {
                Ok(Self { initialized: true })
            } else {
                Err("could not initialize COM for Windows WebView2")
            }
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.initialized {
                // SAFETY: Paired with a successful S_OK / S_FALSE CoInitializeEx on this thread.
                unsafe { CoUninitialize() };
            }
        }
    }

    struct WindowGuard {
        hwnd: HWND,
        bg_brush: HBRUSH,
        icon_big: HICON,
        icon_small: HICON,
    }

    impl WindowGuard {
        fn create(title: &str) -> Result<Self, &'static str> {
            let class_name = wide("SodashitsuWebViewWindow");
            let window_title = wide(title);
            // SAFETY: Registering a simple top-level Win32 window class and creating one window
            // owned by this thread. `wnd_proc` only forwards messages and posts quit on WM_DESTROY.
            unsafe {
                let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                let dpi = GetDpiForSystem().max(96);
                let width = ((1280u32 * dpi) / 96) as i32;
                let height = ((860u32 * dpi) / 96) as i32;
                let bg_brush = CreateSolidBrush(0x0024_1A16);
                let icon_big = create_sodashitsu_icon(64);
                let icon_small = create_sodashitsu_icon(32);
                let hinstance = GetModuleHandleW(ptr::null());
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(wnd_proc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: hinstance,
                    hIcon: icon_big,
                    hCursor: ptr::null_mut(),
                    hbrBackground: bg_brush,
                    lpszMenuName: ptr::null(),
                    lpszClassName: class_name.as_ptr(),
                    hIconSm: icon_small,
                };
                // Ignore ERROR_CLASS_ALREADY_EXISTS if re-registered in the same process.
                let _ = RegisterClassExW(&wc);
                let hwnd = CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    window_title.as_ptr(),
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                    CW_USEDEFAULT,
                    CW_USEDEFAULT,
                    width,
                    height,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    hinstance,
                    ptr::null(),
                );
                if hwnd.is_null() {
                    if !bg_brush.is_null() {
                        DeleteObject(bg_brush as _);
                    }
                    if !icon_big.is_null() {
                        DestroyIcon(icon_big);
                    }
                    if !icon_small.is_null() {
                        DestroyIcon(icon_small);
                    }
                    return Err("could not create the Windows WebView window");
                }
                if !icon_big.is_null() {
                    SendMessageW(hwnd, WM_SETICON, ICON_BIG as WPARAM, icon_big as LPARAM);
                }
                if !icon_small.is_null() {
                    SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, icon_small as LPARAM);
                }
                apply_sodashitsu_titlebar_style(hwnd);
                ShowWindow(hwnd, SW_SHOW);
                Ok(Self {
                    hwnd,
                    bg_brush,
                    icon_big,
                    icon_small,
                })
            }
        }
    }

    impl Drop for WindowGuard {
        fn drop(&mut self) {
            // SAFETY: Only destroy the owned HWND if Win32 has not already destroyed it via WM_CLOSE.
            unsafe {
                if !self.hwnd.is_null() && IsWindow(self.hwnd) != 0 {
                    DestroyWindow(self.hwnd);
                }
                if !self.bg_brush.is_null() {
                    DeleteObject(self.bg_brush as _);
                }
                if !self.icon_big.is_null() {
                    DestroyIcon(self.icon_big);
                }
                if !self.icon_small.is_null() {
                    DestroyIcon(self.icon_small);
                }
            }
        }
    }

    struct Win32Window(HWND);

    impl HasWindowHandle for Win32Window {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let hwnd = NonZeroIsize::new(self.0 as isize).ok_or(HandleError::Unavailable)?;
            let handle = Win32WindowHandle::new(hwnd);
            // SAFETY: `self.0` is a live top-level Win32 HWND owned by `WindowGuard`
            // for the entire lifetime of `Win32Window` and the `WebView` built on it.
            Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) })
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_DESTROY {
            // SAFETY: Standard Win32 quit notification when our top-level window is destroyed.
            unsafe { PostQuitMessage(0) };
            return 0;
        }
        // SAFETY: Forward all other messages (including WM_CLOSE -> DestroyWindow) to Win32 default.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    fn user_data_dir() -> Option<PathBuf> {
        if let Some(dir) = std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(dir));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(local).join("Sodashitsu").join("WebView2"));
        }
        Some(std::env::temp_dir().join("soda-desktop-webview"))
    }

    pub(super) fn run() -> ExitCode {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        if args == ["--help"] {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        let launch = match Launch::parse(&args) {
            Ok(launch) => launch,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::from(2);
            }
        };
        if let Err(error) = display(launch) {
            eprintln!("{error}");
            return ExitCode::from(1);
        }
        ExitCode::SUCCESS
    }

    fn display(launch: Launch) -> Result<(), String> {
        let com = ComGuard::init_sta().map_err(str::to_owned)?;
        let caption = if launch.target.is_some() {
            "操舵室 - エージェント端末"
        } else {
            "操舵室"
        };
        let window = WindowGuard::create(caption).map_err(str::to_owned)?;
        let location = launch.location();
        let endpoint = launch.endpoint;
        let locked_location = launch.target.as_ref().map(|_| location.clone());
        let mut web_context = WebContext::new(user_data_dir());
        let host = Win32Window(window.hwnd);
        let session_token = std::env::var("SODA_SESSION")
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());
        let mut builder = WebViewBuilder::new_with_web_context(&mut web_context)
            .with_incognito(false)
            .with_background_color((18, 22, 34, 255))
            .with_autoplay(true)
            .with_clipboard(true)
            .with_navigation_handler(move |url| {
                url == "about:blank" || permits_navigation(endpoint, locked_location.as_ref(), &url)
            })
            .with_new_window_req_handler(|url, _| {
                if url.starts_with("https://") || url.starts_with("http://") {
                    let op = wide("open");
                    let target = wide(&url);
                    unsafe {
                        windows_sys::Win32::UI::Shell::ShellExecuteW(
                            ptr::null_mut(),
                            op.as_ptr(),
                            target.as_ptr(),
                            ptr::null(),
                            ptr::null(),
                            SW_SHOW,
                        );
                    }
                }
                NewWindowResponse::Deny
            })
            .with_permission_handler(|req| {
                if matches!(
                    req,
                    PermissionKind::ClipboardRead
                        | PermissionKind::Microphone
                        | PermissionKind::Notifications
                ) {
                    PermissionResponse::Allow
                } else {
                    PermissionResponse::Deny
                }
            })
            .with_devtools(false);
        if session_token.is_none() {
            builder = builder.with_url(location.as_str());
        }
        let view = builder
            .build(&host)
            .map_err(|error| format!("could not start the Windows WebView: {error}"))?;
        if let Some(token) = session_token {
            let cookie = wry::cookie::Cookie::build(("soda_rust_session", token))
                .domain(endpoint.address().ip().to_string())
                .path("/")
                .http_only(true)
                .build();
            let _ = view.set_cookie(&cookie);
            view.load_url(location.as_str())
                .map_err(|error| format!("could not navigate the Windows WebView: {error}"))?;
        }

        // SAFETY: Standard Win32 STA message loop on the thread that created `window.hwnd`.
        // `GetMessageW` returns > 0 for messages, 0 on WM_QUIT, and -1 on error.
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        drop(view);
        drop(web_context);
        drop(window);
        drop(com);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::common::{Launch, USAGE, permits_navigation};
    use objc2::rc::Retained;
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSEventMask, NSView,
        NSWindow, NSWindowStyleMask,
    };
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_foundation::{MainThreadMarker, NSDate, NSDefaultRunLoopMode, NSString};
    use raw_window_handle::{
        AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle,
    };
    use std::{
        ffi::c_void,
        process::ExitCode,
        ptr::NonNull,
        sync::atomic::{AtomicBool, Ordering},
    };
    use wry::{NewWindowResponse, PermissionResponse, WebViewBuilder};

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

    struct AppKitViewHost(NonNull<c_void>);

    impl HasWindowHandle for AppKitViewHost {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let handle = AppKitWindowHandle::new(self.0);
            // SAFETY: `self.0` points to the live `NSView` owned by our `NSWindow` for the
            // entire lifetime of `AppKitViewHost` and the `WebView` attached to it.
            Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(handle)) })
        }
    }

    pub(super) fn run() -> ExitCode {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        if args == ["--help"] {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        let launch = match Launch::parse(&args) {
            Ok(launch) => launch,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::from(2);
            }
        };
        if let Err(error) = display(launch) {
            eprintln!("{error}");
            return ExitCode::from(1);
        }
        ExitCode::SUCCESS
    }

    fn display(launch: Launch) -> Result<(), String> {
        STOP_REQUESTED.store(false, Ordering::Release);
        install_signal_handlers();

        let mtm = MainThreadMarker::new()
            .ok_or_else(|| "macOS WebView must run on the main thread".to_owned())?;
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);

        let rect = CGRect::new(CGPoint::new(120.0, 120.0), CGSize::new(960.0, 680.0));
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable;
        // SAFETY: Standard AppKit top-level window creation on the main thread;
        // `setReleasedWhenClosed(false)` ensures `Retained<NSWindow>` owns its lifetime safely.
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
        window.setTitle(&NSString::from_str(launch.title()));
        window.center();
        window.makeKeyAndOrderFront(None);

        let content_view: Retained<NSView> = window
            .contentView()
            .ok_or_else(|| "macOS NSWindow has no contentView".to_owned())?;
        let view_ptr = NonNull::new(Retained::as_ptr(&content_view) as *mut c_void)
            .ok_or_else(|| "macOS NSView pointer was null".to_owned())?;
        let host = AppKitViewHost(view_ptr);

        let location = launch.location();
        let endpoint = launch.endpoint;
        let locked_location = launch.target.as_ref().map(|_| location.clone());
        let view = WebViewBuilder::new()
            .with_url(location.as_str())
            .with_incognito(true)
            .with_navigation_handler(move |url| {
                permits_navigation(endpoint, locked_location.as_ref(), &url)
            })
            .with_new_window_req_handler(|url, _| {
                if url.starts_with("https://") || url.starts_with("http://") {
                    let _ = std::process::Command::new("open").arg(&url).spawn();
                }
                NewWindowResponse::Deny
            })
            .with_permission_handler(|_| PermissionResponse::Deny)
            .with_devtools(false)
            .build(&host)
            .map_err(|error| format!("could not start the macOS WKWebView: {error}"))?;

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
        drop(view);
        drop(content_view);
        drop(window);
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    linux::run()
}

#[cfg(target_os = "windows")]
fn main() -> std::process::ExitCode {
    windows::run()
}

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    macos::run()
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn main() -> std::process::ExitCode {
    eprintln!("the standalone WebView requires Linux, Windows or macOS");
    std::process::ExitCode::from(2)
}
