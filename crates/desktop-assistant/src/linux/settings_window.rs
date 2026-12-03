use super::Worker;
use gtk::{glib, prelude::*};
use sodashitsu_desktop_assistant::preferences::{Error, Preferences, Store, origin};
use sodashitsu_management_client::loopback::Loopback;
use std::{cell::Cell, process::ExitCode, rc::Rc};
use tokio::sync::{mpsc, oneshot, watch};

enum Request {
    Reload,
    Save(Option<Loopback>),
}

#[derive(Clone, Copy)]
enum Update {
    Loading,
    Loaded(Option<Loopback>),
    Saved(Option<Loopback>, bool),
    Failed { error: Error, may_save: bool },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Activity {
    Idle,
    Saving,
    Reloading,
}

const SAVE_CLEANUP: &str = "保存しました。保存後の後片付けを確認できませんでした。";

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
    let activity = Rc::new(Cell::new(Activity::Idle));
    let _window = window(display.clone(), commands, activity.clone());
    gtk::main();
    if !worker.stop() {
        eprintln!("the desktop settings worker ended unexpectedly");
        return ExitCode::from(1);
    }
    if activity.get() == Activity::Saving {
        match *display.borrow() {
            Update::Saved(_, true) => eprintln!("{SAVE_CLEANUP}"),
            Update::Saved(_, false) => {}
            Update::Failed { error, .. } => {
                eprintln!("{}", error_message(error));
                return ExitCode::from(1);
            }
            Update::Loading | Update::Loaded(_) => {
                eprintln!("{}", error_message(Error::OutcomeUnknown));
                return ExitCode::from(1);
            }
        }
    }
    ExitCode::SUCCESS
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
                let Some(previous) = expected.clone() else {
                    updates.send_replace(Update::Failed {
                        error: Error::Unavailable,
                        may_save: false,
                    });
                    continue;
                };
                let mut candidate = previous.clone().unwrap_or_default();
                candidate.server_origin = endpoint;
                match store.save(previous, candidate.clone()).await {
                    Ok(result) => {
                        expected = Some(Some(candidate));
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

async fn load(store: &Store, updates: &watch::Sender<Update>) -> Option<Option<Preferences>> {
    match store.load().await {
        Ok(endpoint) => {
            updates.send_replace(Update::Loaded(
                endpoint.as_ref().and_then(|p| p.server_origin),
            ));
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

fn window(
    mut updates: watch::Receiver<Update>,
    commands: mpsc::Sender<Request>,
    activity: Rc<Cell<Activity>>,
) -> gtk::Window {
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

    let saving = activity.clone();
    let save_entry = entry.clone();
    let save_status = status.clone();
    let save_commands = commands.clone();
    save.connect_clicked(move |button| {
        if saving.get() != Activity::Idle {
            return;
        }
        let text = save_entry.text();
        let endpoint = if text.trim().is_empty() {
            None
        } else {
            let Ok(endpoint) = Loopback::parse(text.trim()) else {
                save_status.set_label("このPCの数値ループバックURLとポートを入力してください。");
                return;
            };
            Some(endpoint)
        };
        if save_commands.try_send(Request::Save(endpoint)).is_ok() {
            saving.set(Activity::Saving);
            button.set_sensitive(false);
            save_entry.set_sensitive(false);
            save_status.set_label("保存中");
        }
    });

    let reloading = activity.clone();
    let reload_entry = entry.clone();
    let reload_status = status.clone();
    reload.connect_clicked(move |button| {
        if reloading.get() == Activity::Idle && commands.try_send(Request::Reload).is_ok() {
            reloading.set(Activity::Reloading);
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
            activity.set(Activity::Idle);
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
            entry.set_text(&endpoint.map(origin).unwrap_or_default());
            let message = if cleanup_incomplete {
                SAVE_CLEANUP
            } else {
                "保存しました。"
            };
            (message, true)
        }
        Update::Failed { error, may_save } => (error_message(error), may_save),
    };
    status.set_label(message);
    entry.set_sensitive(may_save);
    save.set_sensitive(may_save);
    reload.set_sensitive(!matches!(update, Update::Loading));
}

fn error_message(error: Error) -> &'static str {
    match error {
        Error::Conflict => "別の窓で設定が変わりました。再読込みしてください。",
        Error::InvalidDocument => "設定ファイルの形式を読み取れませんでした。",
        Error::OutcomeUnknown => "保存結果を確認できません。再読込みしてください。",
        _ => "設定を読み書きできませんでした。",
    }
}
