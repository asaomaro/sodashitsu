use super::{USAGE, Worker, session};
use gtk::{glib, prelude::*};
use sodashitsu_desktop_assistant::conversation::{self, Role, Target, View};
use sodashitsu_management_client::loopback::Loopback;
use sodashitsu_protocol::pane_invocation::parse_id;
use std::process::ExitCode;
use tokio::sync::{mpsc, watch};

struct Options {
    endpoint: Loopback,
    target: Target,
}

impl Options {
    fn parse(args: &[String]) -> Result<Self, &'static str> {
        let pairs = args.chunks_exact(2);
        if !pairs.remainder().is_empty() {
            return Err(USAGE);
        }
        let mut url = None;
        let mut workspace = None;
        let mut pane = None;
        let mut run = None;
        for pair in pairs {
            let field = match pair[0].as_str() {
                "--url" => &mut url,
                "--workspace" => &mut workspace,
                "--pane" => &mut pane,
                "--run" => &mut run,
                _ => return Err(USAGE),
            };
            if field.replace(pair[1].as_str()).is_some() {
                return Err(USAGE);
            }
        }
        let endpoint = Loopback::parse(url.ok_or(USAGE)?)
            .map_err(|_| "expected a numeric HTTP loopback address with a port")?;
        let id = |value: Option<&str>| {
            parse_id(value.ok_or(USAGE)?).ok_or("expected canonical non-nil target UUIDs")
        };
        Ok(Self {
            endpoint,
            target: Target {
                workspace_id: id(workspace)?,
                pane_id: id(pane)?,
                run_id: id(run)?,
            },
        })
    }
}

pub(super) fn run(args: &[String]) -> ExitCode {
    let (options, session) =
        match Options::parse(args).and_then(|options| Ok((options, session()?))) {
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
    let (updates, display) = watch::channel(View::Connecting);
    let (refresh, reload) = mpsc::channel(1);
    let start = Worker::start("soda-conversation", move |cancelled| async move {
        conversation::follow(
            options.endpoint,
            &session,
            options.target,
            updates,
            reload,
            cancelled,
        )
        .await;
    });
    let Ok(worker) = start else {
        eprintln!("could not start the desktop conversation connection");
        return ExitCode::from(1);
    };
    let _window = window(display, refresh);
    gtk::main();
    if !worker.stop() {
        eprintln!("the desktop conversation connection ended unexpectedly");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

fn window(mut updates: watch::Receiver<View>, refresh_requests: mpsc::Sender<()>) -> gtk::Window {
    let window = gtk::Window::builder()
        .title("操舵室の会話")
        .default_width(680)
        .default_height(480)
        .build();
    let layout = gtk::Box::new(gtk::Orientation::Vertical, 10);
    layout.set_border_width(16);
    window.add(&layout);

    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    layout.pack_start(&status, false, false, 0);

    let text = gtk::TextView::builder()
        .editable(false)
        .wrap_mode(gtk::WrapMode::WordChar)
        .cursor_visible(false)
        .build();
    if let Some(accessible) = text.accessible() {
        accessible.set_name("会話本文");
    }
    let buffer = text.buffer().expect("GTK supplies a text buffer");
    let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.add(&text);
    layout.pack_start(&scroll, true, true, 0);

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let refresh = gtk::Button::with_label("更新");
    refresh.connect_clicked(move |_| {
        let _ = refresh_requests.try_send(());
    });
    actions.pack_start(&refresh, false, false, 0);
    let close = gtk::Button::with_label("閉じる");
    let target = window.downgrade();
    close.connect_clicked(move |_| {
        if let Some(window) = target.upgrade() {
            window.close();
        }
    });
    actions.pack_end(&close, false, false, 0);
    layout.pack_end(&actions, false, false, 0);

    let initial = updates.borrow_and_update().clone();
    render(&status, &buffer, &refresh, &initial);
    window.show_all();
    let watcher = glib::MainContext::default().spawn_local(async move {
        while updates.changed().await.is_ok() {
            let view = updates.borrow_and_update().clone();
            render(&status, &buffer, &refresh, &view);
        }
    });
    window.connect_destroy(move |_| {
        watcher.abort();
        gtk::main_quit();
    });
    window
}

fn render(status: &gtk::Label, body: &gtk::TextBuffer, refresh: &gtk::Button, view: &View) {
    let mut text = String::new();
    let (label, action, available) = match view {
        View::Connecting => ("接続中", "更新", false),
        View::Loading => ("会話を取得中", "更新", false),
        View::Waiting => ("現在の会話はありません", "更新", true),
        View::Disconnected => ("接続が切断されました", "更新", false),
        View::Unavailable => ("指定した実行の会話を取得できませんでした", "更新", true),
        View::AuthorizationRequired => ("認証が必要です", "更新", false),
        View::Conversation {
            lines,
            more,
            partial,
        } => {
            for (index, line) in lines.iter().enumerate() {
                if index > 0 {
                    text.push_str("\n\n");
                }
                text.push_str(match line.role {
                    Role::User => "あなた\n",
                    Role::Assistant => "エージェント\n",
                });
                text.push_str(&line.text);
            }
            let label = match (lines.is_empty(), more, partial) {
                (_, true, _) => "続きがあります",
                (_, false, true) => "一部のメッセージを表示しています",
                (true, false, false) => "会話メッセージはありません",
                (false, false, false) => "",
            };
            (label, if *more { "続きを読む" } else { "更新" }, true)
        }
    };
    status.set_label(label);
    if text.contains('\0') {
        text = text.replace('\0', "\u{fffd}");
    }
    body.set_text(&text);
    refresh.set_label(action);
    refresh.set_sensitive(available);
}
