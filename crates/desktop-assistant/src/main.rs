#[cfg(target_os = "linux")]
mod linux {
    use gtk::{glib, prelude::*};
    use sodashitsu_desktop_assistant::notices::{self, Row, Update, View};
    use sodashitsu_management_client::loopback::{Loopback, validate_session};
    use sodashitsu_protocol::pane_invocation::parse_id;
    use std::process::ExitCode;
    use tokio::sync::{oneshot, watch};
    use uuid::Uuid;

    const USAGE: &str = "Usage: soda-desktop-assistant notices --url http://IP:PORT --workspace UUID\nUse SODA_SESSION from an authenticated local Sodashitsu session.";

    struct Options {
        endpoint: Loopback,
        workspace: Uuid,
        session: String,
    }

    impl Options {
        fn parse(args: &[String]) -> Result<Self, &'static str> {
            let [verb, flags @ ..] = args else {
                return Err(USAGE);
            };
            let (url, workspace) = match flags {
                [a, url, b, workspace] if a == "--url" && b == "--workspace" => (url, workspace),
                [a, workspace, b, url] if a == "--workspace" && b == "--url" => (url, workspace),
                _ => return Err(USAGE),
            };
            if verb != "notices" {
                return Err(USAGE);
            }
            let endpoint = Loopback::parse(url)
                .map_err(|_| "expected a numeric HTTP loopback address with a port")?;
            let workspace = parse_id(workspace).ok_or("invalid workspace UUID")?;
            let session = std::env::var("SODA_SESSION").map_err(|_| "SODA_SESSION is required")?;
            validate_session(&session).map_err(|_| "invalid SODA_SESSION")?;
            Ok(Self {
                endpoint,
                workspace,
                session,
            })
        }
    }

    struct Worker {
        stop: oneshot::Sender<()>,
        thread: std::thread::JoinHandle<()>,
    }

    impl Worker {
        fn start(options: Options, updates: watch::Sender<Update>) -> std::io::Result<Self> {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            let (stop, cancelled) = oneshot::channel();
            let thread = std::thread::Builder::new()
                .name("soda-notices".to_owned())
                .spawn(move || {
                    runtime.block_on(notices::follow(
                        options.endpoint,
                        &options.session,
                        options.workspace,
                        updates,
                        None,
                        cancelled,
                    ));
                })?;
            Ok(Self { stop, thread })
        }

        fn stop(self) -> bool {
            let _ = self.stop.send(());
            self.thread.join().is_ok()
        }
    }

    pub fn run() -> ExitCode {
        let args = std::env::args_os()
            .skip(1)
            .map(|arg| arg.into_string())
            .collect::<Result<Vec<_>, _>>();
        let Ok(args) = args else {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        };
        if args == ["--help"] {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        let options = match Options::parse(&args) {
            Ok(options) => options,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::from(2);
            }
        };
        if gtk::init().is_err() {
            eprintln!("could not open the Linux desktop display");
            return ExitCode::from(1);
        }
        let (updates, display) = watch::channel(Update::connecting());
        let worker = match Worker::start(options, updates) {
            Ok(worker) => worker,
            Err(_) => {
                eprintln!("could not start the desktop notice connection");
                return ExitCode::from(1);
            }
        };
        let _window = window(display);
        gtk::main();
        if !worker.stop() {
            eprintln!("the desktop notice connection ended unexpectedly");
            return ExitCode::from(1);
        }
        ExitCode::SUCCESS
    }

    fn window(mut updates: watch::Receiver<Update>) -> gtk::Window {
        let window = gtk::Window::builder()
            .title("操舵室の待機通知")
            .default_width(380)
            .default_height(300)
            .build();

        let layout = gtk::Box::new(gtk::Orientation::Vertical, 12);
        layout.set_border_width(16);
        let status = gtk::Label::new(None);
        status.set_xalign(0.0);
        layout.pack_start(&status, false, false, 0);

        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::None);
        let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.add(&list);
        layout.pack_start(&scroll, true, true, 0);

        let close = gtk::Button::with_label("閉じる");
        close.set_halign(gtk::Align::End);
        let reference = window.downgrade();
        close.connect_clicked(move |_| {
            if let Some(window) = reference.upgrade() {
                window.close();
            }
        });
        layout.pack_end(&close, false, false, 0);
        window.add(&layout);

        let initial = updates.borrow_and_update().clone();
        render(&status, &list, &initial.view);
        initial.rendered();
        window.show_all();

        let watcher = glib::MainContext::default().spawn_local(async move {
            while updates.changed().await.is_ok() {
                let update = updates.borrow_and_update().clone();
                render(&status, &list, &update.view);
                update.rendered();
            }
        });
        window.connect_destroy(move |_| {
            watcher.abort();
            gtk::main_quit();
        });
        window
    }

    fn render(status: &gtk::Label, list: &gtk::ListBox, update: &View) {
        for child in list.children() {
            list.remove(&child);
        }
        status.set_label(&match update {
            View::Connecting => "接続中".to_owned(),
            View::Disconnected => "接続が切断されました".to_owned(),
            View::AuthorizationRequired => "認証が必要です".to_owned(),
            View::Connected { waiting, deferred } => {
                add_rows(list, waiting);
                let heading = gtk::Label::new(Some(&format!("先送り {}件", deferred.len())));
                heading.set_xalign(0.0);
                heading.set_margin_top(12);
                list.add(&heading);
                add_rows(list, deferred);
                format!("入力待ち {}件", waiting.len())
            }
        });
        list.show_all();
    }

    fn add_rows(list: &gtk::ListBox, rows: &[Row]) {
        for row in rows {
            let pane = row.pane_id.as_hyphenated().to_string();
            let run = row.run_id.as_hyphenated().to_string();
            let label =
                gtk::Label::new(Some(&format!("ペイン {}  実行 {}", &pane[..8], &run[..8])));
            label.set_xalign(0.0);
            label.set_margin_top(6);
            label.set_margin_bottom(6);
            list.add(&label);
        }
    }
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    linux::run()
}

#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("the native desktop notice window requires Linux");
    std::process::ExitCode::from(2)
}
