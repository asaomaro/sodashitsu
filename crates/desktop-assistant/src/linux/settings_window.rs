use super::Worker;
use gtk::{glib, prelude::*};
use sodashitsu_desktop_assistant::preferences::{Error, Store, origin};
use sodashitsu_management_client::loopback::Loopback;
use std::{cell::Cell, process::ExitCode, rc::Rc};
use tokio::sync::{mpsc, oneshot, watch};

enum Request {
    Reload,
    Save(Loopback),
}

#[derive(Clone, Copy)]
enum Update {
    Loading,
    Loaded(Option<Loopback>),
    Saved(Loopback, bool),
    Failed { error: Error, may_save: bool },
}

pub(super) fn run() -> ExitCode {
    let Ok(store) = Store::for_current_user() else {
        eprintln!("could not locate desktop settings");
        return ExitCode::from(1);
    };
    if gtk::init().is_err() {
        eprintln!("could not open the Linux desktop display");
        return ExitCode::from(1);
    }
    let (updates, display) = watch::channel(Update::Loading);
    let (commands, actions) = mpsc::channel(1);
    let worker = Worker::start("soda-settings", move |stop| {
        work(store, updates, actions, stop)
    });
    let Ok(worker) = worker else {
        eprintln!("could not start the desktop settings worker");
        return ExitCode::from(1);
    };
    let _window = window(display, commands);
    gtk::main();
    if worker.stop() {
        ExitCode::SUCCESS
    } else {
        eprintln!("the desktop settings worker ended unexpectedly");
        ExitCode::from(1)
    }
}

async fn work(
    store: Store,
    updates: watch::Sender<Update>,
    mut actions: mpsc::Receiver<Request>,
    mut stop: oneshot::Receiver<()>,
) {
    let mut expected = load(&store, &updates).await;
    loop {
        let action = tokio::select! {
            biased;
            action = actions.recv() => action,
            _ = &mut stop => None,
        };
        let update = match action {
            Some(Request::Reload) => {
                expected = load(&store, &updates).await;
                continue;
            }
            Some(Request::Save(endpoint)) => {
                let Some(previous) = expected else {
                    updates.send_replace(Update::Failed {
                        error: Error::Unavailable,
                        may_save: false,
                    });
                    continue;
                };
                match store.save(previous, endpoint).await {
                    Ok(result) => {
                        expected = Some(Some(endpoint));
                        Update::Saved(endpoint, result.cleanup_incomplete)
                    }
                    Err(error) => {
                        if matches!(
                            error,
                            Error::Conflict | Error::InvalidDocument | Error::OutcomeUnknown
                        ) {
                            expected = None;
                        }
                        Update::Failed {
                            error,
                            may_save: expected.is_some(),
                        }
                    }
                }
            }
            None => return,
        };
        updates.send_replace(update);
    }
}

async fn load(store: &Store, updates: &watch::Sender<Update>) -> Option<Option<Loopback>> {
    match store.load().await {
        Ok(endpoint) => {
            updates.send_replace(Update::Loaded(endpoint));
            Some(endpoint)
        }
        Err(error) => {
            updates.send_replace(Update::Failed {
                error,
                may_save: false,
            });
            None
        }
    }
}

fn window(mut updates: watch::Receiver<Update>, commands: mpsc::Sender<Request>) -> gtk::Window {
    let window = gtk::Window::builder()
        .title("操舵室の設定")
        .default_width(460)
        .build();
    let layout = gtk::Box::new(gtk::Orientation::Vertical, 12);
    layout.set_border_width(16);
    window.add(&layout);

    let label = gtk::Label::new(Some("接続先"));
    label.set_xalign(0.0);
    layout.pack_start(&label, false, false, 0);
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("http://127.0.0.1:4400"));
    if let Some(accessible) = entry.accessible() {
        accessible.set_name("接続先URL");
    }
    layout.pack_start(&entry, false, false, 0);

    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.set_line_wrap(true);
    layout.pack_start(&status, false, false, 0);

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let reload = gtk::Button::with_label("再読込み");
    let save = gtk::Button::with_label("保存");
    let close = gtk::Button::with_label("閉じる");
    let reference = window.downgrade();
    close.connect_clicked(move |_| {
        if let Some(window) = reference.upgrade() {
            window.close();
        }
    });
    actions.pack_start(&save, false, false, 0);
    actions.pack_start(&reload, false, false, 0);
    actions.pack_end(&close, false, false, 0);
    layout.pack_end(&actions, false, false, 0);

    let busy = Rc::new(Cell::new(false));
    let saving = busy.clone();
    let save_entry = entry.clone();
    let save_status = status.clone();
    let save_commands = commands.clone();
    save.connect_clicked(move |button| {
        if saving.get() {
            return;
        }
        let text = save_entry.text();
        let Ok(endpoint) = Loopback::parse(text.trim()) else {
            save_status.set_label("このPCの数値ループバックURLとポートを入力してください。");
            return;
        };
        if save_commands.try_send(Request::Save(endpoint)).is_ok() {
            saving.set(true);
            button.set_sensitive(false);
            save_entry.set_sensitive(false);
            save_status.set_label("保存中");
        }
    });

    let reloading = busy.clone();
    let reload_entry = entry.clone();
    let reload_status = status.clone();
    reload.connect_clicked(move |button| {
        if !reloading.get() && commands.try_send(Request::Reload).is_ok() {
            reloading.set(true);
            button.set_sensitive(false);
            reload_entry.set_sensitive(false);
            reload_status.set_label("読込み中");
        }
    });

    render(
        *updates.borrow_and_update(),
        &entry,
        &status,
        &save,
        &reload,
    );
    window.show_all();
    let watcher = glib::MainContext::default().spawn_local(async move {
        while updates.changed().await.is_ok() {
            render(
                *updates.borrow_and_update(),
                &entry,
                &status,
                &save,
                &reload,
            );
            busy.set(false);
        }
    });
    window.connect_destroy(move |_| {
        watcher.abort();
        gtk::main_quit();
    });
    window
}

fn render(
    update: Update,
    entry: &gtk::Entry,
    status: &gtk::Label,
    save: &gtk::Button,
    reload: &gtk::Button,
) {
    let (message, may_save) = match update {
        Update::Loading => ("読込み中", false),
        Update::Loaded(endpoint) => {
            entry.set_text(&endpoint.map(origin).unwrap_or_default());
            ("", true)
        }
        Update::Saved(endpoint, cleanup_incomplete) => {
            entry.set_text(&origin(endpoint));
            let message = if cleanup_incomplete {
                "保存しました。保存後の後片付けを確認できませんでした。"
            } else {
                "保存しました。"
            };
            (message, true)
        }
        Update::Failed { error, may_save } => {
            let message = match error {
                Error::Conflict => "別の窓で設定が変わりました。再読込みしてください。",
                Error::InvalidDocument => "設定ファイルの形式を読み取れませんでした。",
                Error::OutcomeUnknown => "保存結果を確認できません。再読込みしてください。",
                _ => "設定を読み書きできませんでした。",
            };
            (message, may_save)
        }
    };
    status.set_label(message);
    entry.set_sensitive(may_save);
    save.set_sensitive(may_save);
    reload.set_sensitive(!matches!(update, Update::Loading));
}
