#[cfg(target_os = "linux")]
mod webview_clipboard;

#[cfg(target_os = "linux")]
mod linux {
    use super::webview_clipboard::{Backend, Clipboard};
    use gtk::prelude::*;
    use sodashitsu_management_client::loopback::Loopback;
    use sodashitsu_protocol::pane_invocation::parse_id;
    use std::{ffi::OsString, net::IpAddr, process::ExitCode, rc::Rc};
    use url::{Host, Url};
    use uuid::Uuid;
    use webkit2gtk::{InputMethodContextExt, WebViewExt};
    use wry::{
        NewWindowResponse, PermissionResponse, WebViewBuilder, WebViewBuilderExtUnix,
        WebViewExtUnix,
    };

    const USAGE: &str = "Usage: soda-desktop-webview --url http://IP:PORT [--workspace UUID --pane UUID --run UUID]";

    struct Launch {
        endpoint: Loopback,
        target: Option<Target>,
    }

    struct Target {
        workspace: Uuid,
        pane: Uuid,
        run: Uuid,
    }

    impl Launch {
        fn parse(args: &[OsString]) -> Result<Self, &'static str> {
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

        fn location(&self) -> Url {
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
        let title = match &launch.target {
            Some(_) => "エージェント端末 WebView",
            None => "操舵室 WebView",
        };
        let window = gtk::Window::builder()
            .title(title)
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

    fn permits_navigation(endpoint: Loopback, pinned: Option<&Url>, candidate: &str) -> bool {
        match pinned {
            Some(location) => Url::parse(candidate).is_ok_and(|parsed| parsed == *location),
            None => permits(endpoint, candidate),
        }
    }

    fn permits(endpoint: Loopback, candidate: &str) -> bool {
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
fn main() -> std::process::ExitCode {
    linux::run()
}

#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("the standalone GTK WebView requires Linux");
    std::process::ExitCode::from(2)
}
