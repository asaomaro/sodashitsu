#[cfg(target_os = "linux")]
mod webview_clipboard;

#[cfg(target_os = "linux")]
mod linux {
    use super::webview_clipboard::Clipboard;
    use gtk::prelude::*;
    use sodashitsu_management_client::loopback::Loopback;
    use std::{net::IpAddr, process::ExitCode, rc::Rc};
    use url::{Host, Url};
    use wry::{NewWindowResponse, PermissionResponse, WebViewBuilder, WebViewBuilderExtUnix};

    const USAGE: &str = "Usage: soda-desktop-webview --url http://IP:PORT";

    pub(super) fn run() -> ExitCode {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        if args == ["--help"] {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        let [flag, value] = args.as_slice() else {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        };
        let Some(endpoint) = value
            .to_str()
            .filter(|_| flag == "--url")
            .and_then(|value| Loopback::parse(value).ok())
        else {
            eprintln!("expected a numeric HTTP loopback address with a port");
            return ExitCode::from(2);
        };
        if gtk::init().is_err() {
            eprintln!("could not open the Linux desktop display");
            return ExitCode::from(1);
        }
        if display(endpoint).is_err() {
            eprintln!("could not start the Linux WebView");
            return ExitCode::from(1);
        }
        ExitCode::SUCCESS
    }

    fn display(endpoint: Loopback) -> wry::Result<()> {
        let window = gtk::Window::builder()
            .title("操舵室 WebView")
            .default_width(960)
            .default_height(680)
            .build();
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        window.add(&content);
        let origin = format!("http://{}/", endpoint.address());
        let clipboard = Clipboard::new(
            Url::parse(&origin)
                .expect("validated numeric loopback URL")
                .origin()
                .ascii_serialization(),
        );
        let view = Rc::new(
            WebViewBuilder::new()
                .with_url(origin)
                .with_incognito(true)
                .with_navigation_handler(move |url| permits(endpoint, &url))
                .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
                .with_permission_handler(|_| PermissionResponse::Deny)
                .with_devtools(false)
                .build_gtk(&content)?,
        );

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
        paste.set_focus_on_click(false);
        paste.set_can_focus(false);
        let paste_clipboard = Rc::downgrade(&clipboard);
        let paste_view = Rc::downgrade(&view);
        paste.connect_clicked(move |_| {
            if let (Some(clipboard), Some(view)) = (paste_clipboard.upgrade(), paste_view.upgrade())
            {
                clipboard.paste(&view);
            }
        });
        actions.pack_start(&paste, false, false, 0);
        actions.pack_end(&close, false, false, 0);
        content.pack_end(&actions, false, false, 0);
        window.connect_destroy(|_| gtk::main_quit());
        window.show_all();
        gtk::main();
        clipboard.cancel();
        drop(view);
        Ok(())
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
