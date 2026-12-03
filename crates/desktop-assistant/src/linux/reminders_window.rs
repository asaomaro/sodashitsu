use super::{USAGE, Worker, endpoint, load_preferences, session};
use gtk::atk::prelude::*;
use gtk::{glib, prelude::*};
use sodashitsu_desktop_assistant::{
    preferences::Store,
    reminder_voice::{Event as VoiceEvent, Voice},
    reminders::{self, Action, Change, ChangeResult, Update},
};
use sodashitsu_protocol::desktop_reminders::CreateReservation;
use std::{
    cell::{Cell, RefCell},
    process::ExitCode,
    rc::Rc,
};
use tokio::sync::{mpsc, oneshot, watch};
use uuid::Uuid;

pub fn run(flags: &[String]) -> ExitCode {
    let mut url = None;
    let mut voice_profile = None;
    let mut args = flags.iter();
    while let Some(flag) = args.next() {
        match (flag.as_str(), args.next()) {
            ("--url", Some(value)) if url.is_none() => url = Some(value.as_str()),
            ("--voice-profile", Some(value)) if voice_profile.is_none() => {
                voice_profile = Some(std::path::PathBuf::from(value))
            }
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let preferences = match load_preferences() {
        Ok(preferences) => Some(preferences),
        Err(error) => {
            eprintln!("{error}");
            None
        }
    };
    let endpoint = match url {
        Some(url) => endpoint(Some(url)),
        None => preferences
            .as_ref()
            .ok_or("could not read desktop settings")
            .and_then(|p| {
                p.server_origin
                    .ok_or("use --url or save the desktop connection address in settings")
            }),
    };
    let endpoint = match endpoint {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let session = match session() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let store = match Store::for_current_user() {
        Ok(v) => v,
        Err(_) => {
            eprintln!("could not locate desktop settings");
            return ExitCode::from(1);
        }
    };
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(v) => v,
        Err(_) => return ExitCode::from(1),
    };
    let device = match rt.block_on(store.device_id()) {
        Ok(v) => v,
        Err(_) => {
            eprintln!("could not read desktop device identity");
            return ExitCode::from(1);
        }
    };
    if gtk::init().is_err() {
        eprintln!("could not open the Linux desktop display");
        return ExitCode::from(1);
    }
    let (updates, display) = watch::channel(Update::connecting());
    let (actions, requests) = mpsc::channel(1);
    let saved = preferences.map(|p| p.voice).unwrap_or_default();
    let (voice_profile, speaker) = resolve_voice(voice_profile, &saved);
    let voice = Voice::start(voice_profile, speaker, saved.enabled, saved.muted);
    let voice_events = voice.events.clone();
    let follow_voice = voice_events.clone();
    let voice_status = voice_events.clone();
    let worker = match Worker::start("soda-reminders", move |stop: oneshot::Receiver<()>| {
        reminders::follow_with_voice(
            endpoint,
            session,
            device,
            updates,
            requests,
            stop,
            Some(follow_voice),
        )
    }) {
        Ok(v) => v,
        Err(_) => return ExitCode::from(1),
    };
    let window = window(
        display,
        actions,
        voice_events,
        voice_status,
        saved.enabled,
        saved.muted,
    );
    let signals: Vec<_> = [nix::libc::SIGINT, nix::libc::SIGTERM]
        .into_iter()
        .map(|signal| {
            let weak = window.downgrade();
            glib::source::unix_signal_add_local(signal, move || {
                if let Some(window) = weak.upgrade() {
                    window.close();
                }
                glib::ControlFlow::Continue
            })
        })
        .collect();
    gtk::main();
    let _ = voice.events.send(VoiceEvent::Shutdown);
    let worker_ok = worker.stop();
    let voice_ok = voice.shutdown();
    for signal in signals {
        signal.remove();
    }
    if worker_ok && voice_ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn resolve_voice(
    explicit: Option<std::path::PathBuf>,
    saved: &sodashitsu_desktop_assistant::preferences::VoicePreferences,
) -> (Option<std::path::PathBuf>, Option<u32>) {
    match explicit {
        Some(path) => (Some(path), None),
        None => (
            saved.profile.as_ref().map(std::path::PathBuf::from),
            saved.speaker.map(|v| v as u32),
        ),
    }
}

fn local_time(date: &str, time: &str) -> Result<u64, &'static str> {
    let ms = local_time_in(&glib::TimeZone::local(), date, time)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "現在時刻を取得できません。")?
        .as_millis() as u64;
    if ms <= now || ms > now.saturating_add(366 * 24 * 60 * 60 * 1000) {
        return Err("現在より後、366日以内の日時を指定してください。");
    }
    Ok(ms)
}
fn local_time_in(zone: &glib::TimeZone, date: &str, time: &str) -> Result<u64, &'static str> {
    let d: Vec<_> = date.split('-').collect();
    let t: Vec<_> = time.split(':').collect();
    if d.len() != 3
        || d[0].len() != 4
        || d[1].len() != 2
        || d[2].len() != 2
        || !(t.len() == 2 || t.len() == 3)
        || t.iter().any(|v| v.len() != 2)
        || !date.bytes().all(|b| b.is_ascii_digit() || b == b'-')
        || !time.bytes().all(|b| b.is_ascii_digit() || b == b':')
    {
        return Err("日時は YYYY-MM-DD と HH:MM[:SS] で入力してください。");
    }
    let parse = |s: &str| s.parse::<i32>().map_err(|_| "日時が不正です。");
    let (y, m, d, h, min, s) = (
        parse(d[0])?,
        parse(d[1])?,
        parse(d[2])?,
        parse(t[0])?,
        parse(t[1])?,
        if t.len() == 3 { parse(t[2])? } else { 0 },
    );
    let naive = glib::DateTime::new(&glib::TimeZone::utc(), y, m, d, h, min, s as f64)
        .map_err(|_| "存在しない日時です。")?
        .to_unix();
    let first = zone.find_interval(glib::TimeType::Universal, naive - 172800);
    let last = zone.find_interval(glib::TimeType::Universal, naive + 172800);
    if first < 0 || last < first {
        return Err("日時を変換できません。");
    }
    let mut candidates = Vec::new();
    for interval in first..=last {
        let candidate = naive - i64::from(zone.offset(interval));
        if let Ok(dt) = glib::DateTime::from_unix_utc(candidate).and_then(|v| v.to_timezone(zone)) {
            if (
                dt.year(),
                dt.month(),
                dt.day_of_month(),
                dt.hour(),
                dt.minute(),
                dt.second(),
            ) == (y, m, d, h, min, s)
                && !candidates.contains(&candidate)
            {
                candidates.push(candidate);
            }
        }
    }
    if candidates.len() != 1 {
        return Err("この地域では存在しないか、二通りに解釈される日時です。");
    }
    u64::try_from(candidates[0])
        .map_err(|_| "現在より後の日時を指定してください。")?
        .checked_mul(1000)
        .ok_or("日時が範囲外です。")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_missing_and_ambiguous_local_times() {
        let zone = glib::TimeZone::new(Some("America/New_York"));
        assert!(local_time_in(&zone, "2027-03-14", "02:30").is_err());
        assert!(local_time_in(&zone, "2027-11-07", "01:30").is_err());
        assert!(local_time_in(&zone, "2027-11-07", "03:30").is_ok());
        assert!(local_time_in(&zone, "2027-02-30", "03:30").is_err());
    }
    #[test]
    fn explicit_profile_replaces_saved_profile_and_speaker_together() {
        let saved = sodashitsu_desktop_assistant::preferences::VoicePreferences {
            profile: Some("/saved".into()),
            speaker: Some(23),
            enabled: true,
            muted: true,
        };
        assert_eq!(
            resolve_voice(None, &saved),
            (Some("/saved".into()), Some(23))
        );
        assert_eq!(
            resolve_voice(Some("/explicit".into()), &saved),
            (Some("/explicit".into()), None)
        );
    }
}

fn label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_line_wrap(true);
    label
}
fn window(
    mut updates: watch::Receiver<Update>,
    actions: mpsc::Sender<Action>,
    voice: sodashitsu_desktop_assistant::reminder_voice::Sender,
    voice_status: sodashitsu_desktop_assistant::reminder_voice::Sender,
    initial_enabled: bool,
    initial_muted: bool,
) -> gtk::Window {
    let window = gtk::Window::builder()
        .title("リマインダー")
        .default_width(560)
        .default_height(560)
        .build();
    let layout = gtk::Box::new(gtk::Orientation::Vertical, 8);
    layout.set_border_width(16);
    let status = label("接続中");
    status.set_can_focus(true);
    status.set_selectable(true);
    layout.pack_start(&status, false, false, 0);
    let audio = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let enabled = gtk::CheckButton::with_label("音声で知らせる");
    let mute = gtk::CheckButton::with_label("ミュート");
    enabled.set_active(initial_enabled);
    mute.set_active(initial_muted);
    let stop_voice = gtk::Button::with_label("音声を停止");
    let audio_status = label("音声を準備中");
    audio.pack_start(&enabled, false, false, 0);
    audio.pack_start(&mute, false, false, 0);
    audio.pack_start(&stop_voice, false, false, 0);
    layout.pack_start(&audio, false, false, 0);
    layout.pack_start(&audio_status, false, false, 0);
    let sender = voice.clone();
    enabled.connect_toggled(move |button| {
        let _ = sender.send(VoiceEvent::Enabled(button.is_active()));
    });
    let sender = voice.clone();
    mute.connect_toggled(move |button| {
        let _ = sender.send(VoiceEvent::Muted(button.is_active()));
    });
    stop_voice.connect_clicked(move |_| {
        let _ = voice.send(VoiceEvent::Stop);
    });
    glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
        audio_status.set_text(&voice_status.status());
        glib::ControlFlow::Continue
    });
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let create = gtk::Button::with_label("新しい予約");
    create.set_sensitive(false);
    let refresh = gtk::Button::with_label("更新");
    let resume = gtk::Button::with_label("入力を再開");
    resume.set_sensitive(false);
    bar.pack_start(&create, false, false, 0);
    bar.pack_start(&refresh, false, false, 0);
    bar.pack_start(&resume, false, false, 0);
    layout.pack_start(&bar, false, false, 0);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    scroll.add(&list);
    layout.pack_start(&scroll, true, true, 0);
    let close = gtk::Button::with_label("閉じる");
    layout.pack_start(&close, false, false, 0);
    window.add(&layout);
    let weak = window.downgrade();
    close.connect_clicked(move |_| {
        if let Some(w) = weak.upgrade() {
            w.close();
        }
    });
    let send = actions.clone();
    refresh.connect_clicked(move |_| {
        let _ = send.try_send(Action::Refresh);
    });
    let owner = window.clone();
    let refresh_after_resume = actions.clone();
    resume.connect_clicked(move |_| {
        if let Some(child) = hidden_dialog(&owner) {
            child.show();
            child.present();
            let _ = refresh_after_resume.try_send(Action::Refresh);
        }
    });
    let parent = window.clone();
    let send = actions.clone();
    let form_updates = updates.clone();
    create.connect_clicked(move |button| form(&parent, button, send.clone(), form_updates.clone()));
    let last = Rc::new(RefCell::new(None::<u64>));
    let parent = window.clone();
    let heading = status.clone();
    let watcher = glib::MainContext::default().spawn_local(async move {
        loop {
            let update = updates.borrow_and_update().clone();
            status.set_text(&update.status);
            let connected = update.snapshot.is_some() && update.authorized;
            resume.set_sensitive(connected && hidden_dialog(&parent).is_some());
            create.set_sensitive(connected && !update.pending && hidden_dialog(&parent).is_none());
            list.set_sensitive(connected && (!update.pending || update.unknown_ready));
            let key = update.snapshot.as_ref().map(|s| s.revision);
            if *last.borrow() != key {
                let focused = parent.focused_widget().map(|w| w.widget_name().to_string());
                let mut candidates = Vec::new();
                let old_names: Vec<String> = list
                    .children()
                    .into_iter()
                    .filter_map(|child| child.downcast::<gtk::Box>().ok())
                    .flat_map(|row| row.children())
                    .filter_map(|child| child.downcast::<gtk::Button>().ok())
                    .map(|button| button.widget_name().to_string())
                    .collect();
                for child in list.children() {
                    list.remove(&child);
                }
                if let Some(snapshot) = &update.snapshot {
                    list.pack_start(&label("予約"), false, false, 0);
                    for item in &snapshot.reservations {
                        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                        let date = glib::DateTime::from_unix_local((item.due_at_ms / 1000) as i64)
                            .ok()
                            .and_then(|v| v.format("%Y-%m-%d %H:%M:%S").ok())
                            .map(|v| v.to_string())
                            .unwrap_or_default();
                        row.pack_start(
                            &label(&format!(
                                "{date}　{}{}",
                                item.title,
                                if item.delivered {
                                    "（到着済み）"
                                } else {
                                    ""
                                }
                            )),
                            true,
                            true,
                            0,
                        );
                        let button = gtk::Button::with_label("削除");
                        button.set_sensitive(connected && !update.pending);
                        button.set_widget_name(&format!("reservation-{}", item.id));
                        candidates.push(button.clone());
                        let p = parent.clone();
                        let send = actions.clone();
                        let title = item.title.clone();
                        let id = item.id;
                        let receiver = updates.clone();
                        let fallback = heading.clone();
                        let focus_list = list.clone();
                        button.connect_clicked(move |b| {
                            confirm_remove(
                                &p,
                                b,
                                &title,
                                id,
                                send.clone(),
                                receiver.clone(),
                                FocusReturn::new(&focus_list, &fallback, "reservation-", b),
                            )
                        });
                        row.pack_start(&button, false, false, 0);
                        list.pack_start(&row, false, false, 0);
                    }
                    list.pack_start(&label("届いたお知らせ"), false, false, 0);
                    for item in &snapshot.inbox {
                        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                        row.pack_start(&label(&item.title), true, true, 0);
                        let button = gtk::Button::with_label("本文を開く");
                        button.set_widget_name(&format!("arrival-{}", item.id));
                        candidates.push(button.clone());
                        let p = parent.clone();
                        let send = actions.clone();
                        let item = item.clone();
                        let receiver = updates.clone();
                        let fallback = heading.clone();
                        let focus_list = list.clone();
                        button.connect_clicked(move |b| {
                            detail(
                                &p,
                                b,
                                &item.title,
                                &item.body,
                                item.id,
                                send.clone(),
                                receiver.clone(),
                                FocusReturn::new(&focus_list, &fallback, "arrival-", b),
                            )
                        });
                        row.pack_start(&button, false, false, 0);
                        list.pack_start(&row, false, false, 0);
                    }
                }
                *last.borrow_mut() = key;
                list.show_all();
                if parent.is_active()
                    && let Some(name) = focused
                    && (name.starts_with("reservation-") || name.starts_with("arrival-"))
                {
                    if let Some(button) = candidates
                        .iter()
                        .find(|button| button.widget_name().as_str() == name)
                    {
                        button.grab_focus();
                    } else {
                        let prefix = if name.starts_with("reservation-") {
                            "reservation-"
                        } else {
                            "arrival-"
                        };
                        let old_index = old_names
                            .iter()
                            .filter(|n| n.starts_with(prefix))
                            .position(|n| n == &name)
                            .unwrap_or(0);
                        let same: Vec<_> = candidates
                            .iter()
                            .filter(|button| button.widget_name().starts_with(prefix))
                            .collect();
                        if let Some(button) = same.get(old_index.min(same.len().saturating_sub(1)))
                        {
                            button.grab_focus();
                        } else {
                            heading.grab_focus();
                        }
                    }
                }
                let _ = &heading;
            }
            for button in row_buttons(&list, "reservation-") {
                button.set_sensitive(connected && !update.pending);
            }
            if updates.changed().await.is_err() {
                break;
            }
        }
    });
    window.connect_destroy(move |_| {
        watcher.abort();
        gtk::main_quit();
    });
    window.show_all();
    window
}
fn dialog(parent: &gtk::Window, title: &str) -> gtk::Dialog {
    gtk::Dialog::builder()
        .title(title)
        .transient_for(parent)
        .modal(true)
        .destroy_with_parent(true)
        .build()
}
fn hidden_dialog(parent: &gtk::Window) -> Option<gtk::Window> {
    gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|w| !w.is_visible() && w.transient_for().as_ref() == Some(parent))
}
#[derive(Clone)]
struct FocusReturn {
    list: gtk::Box,
    heading: gtk::Label,
    prefix: &'static str,
    index: usize,
    name: String,
}
impl FocusReturn {
    fn new(
        list: &gtk::Box,
        heading: &gtk::Label,
        prefix: &'static str,
        origin: &gtk::Button,
    ) -> Self {
        let index = row_buttons(list, prefix)
            .iter()
            .position(|b| b == origin)
            .unwrap_or(0);
        Self {
            list: list.clone(),
            heading: heading.clone(),
            prefix,
            index,
            name: origin.widget_name().to_string(),
        }
    }
    fn restore(self) {
        glib::idle_add_local_once(move || {
            let buttons = row_buttons(&self.list, self.prefix);
            let target: gtk::Widget = if let Some(button) = buttons
                .iter()
                .find(|button| button.widget_name().as_str() == self.name)
                .or_else(|| buttons.get(self.index.min(buttons.len().saturating_sub(1))))
            {
                button.clone().upcast()
            } else {
                self.heading.clone().upcast()
            };
            if let Some(parent) = target
                .toplevel()
                .and_then(|w| w.downcast::<gtk::Window>().ok())
            {
                gtk::prelude::GtkWindowExt::set_focus(&parent, Some(&target));
                if parent.has_toplevel_focus() {
                    target.grab_focus();
                }
            }
        });
    }
}
fn row_buttons(list: &gtk::Box, prefix: &str) -> Vec<gtk::Button> {
    list.children()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Box>().ok())
        .flat_map(|row| row.children())
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .filter(|button| button.widget_name().starts_with(prefix))
        .collect()
}
fn restore(dialog: &gtk::Dialog, origin: &gtk::Button) {
    dialog.close();
    origin.grab_focus();
}
fn close_on_disconnect(
    dialog: &gtk::Dialog,
    mut updates: watch::Receiver<Update>,
    active: Rc<Cell<bool>>,
) {
    let weak = dialog.downgrade();
    glib::MainContext::default().spawn_local(async move {
        while updates.changed().await.is_ok() {
            let update = updates.borrow_and_update().clone();
            let Some(dialog) = weak.upgrade() else {
                break;
            };
            if !update.authorized {
                dialog.hide();
                active.set(false);
                dialog.close();
                break;
            }
            if update.snapshot.is_none() {
                dialog.hide();
            }
        }
    });
}
fn form(
    parent: &gtk::Window,
    origin: &gtk::Button,
    actions: mpsc::Sender<Action>,
    updates: watch::Receiver<Update>,
) {
    let d = dialog(parent, "新しい予約");
    let box_ = d.content_area();
    box_.set_spacing(8);
    box_.set_border_width(12);
    let active = Rc::new(Cell::new(false));
    close_on_disconnect(&d, updates.clone(), active.clone());
    let date = gtk::Entry::new();
    let time = gtk::Entry::new();
    let title = gtk::Entry::new();
    let body = gtk::TextView::new();
    body.set_wrap_mode(gtk::WrapMode::WordChar);
    let body_scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    body_scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    body_scroll.set_size_request(400, 100);
    body_scroll.add(&body);
    for (widget, name) in [(&date, "日付"), (&time, "時刻"), (&title, "見出し")] {
        if let Some(a) = widget.accessible() {
            a.set_name(name);
        }
    }
    if let Some(a) = body.accessible() {
        a.set_name("本文");
    }
    for (name, widget) in [
        ("日付 (YYYY-MM-DD)", date.clone()),
        ("時刻 (HH:MM[:SS])", time.clone()),
        ("見出し", title.clone()),
    ] {
        let l = label(name);
        l.set_mnemonic_widget(Some(&widget));
        box_.pack_start(&l, false, false, 0);
        box_.pack_start(&widget, false, false, 0);
    }
    box_.pack_start(&label("本文"), false, false, 0);
    box_.pack_start(&body_scroll, true, true, 0);
    let error = label("");
    box_.pack_start(&error, false, false, 0);
    d.add_button("キャンセル", gtk::ResponseType::Cancel);
    d.add_button("更新", gtk::ResponseType::Other(1));
    d.add_button("保存", gtk::ResponseType::Accept);
    let origin = origin.clone();
    let first = date.clone();
    d.connect_response(move |d, response| {
        if response == gtk::ResponseType::Other(2) {
            return;
        }
        if response == gtk::ResponseType::Other(1) {
            let _ = actions.try_send(Action::Refresh);
            return;
        }
        if response != gtk::ResponseType::Accept {
            restore(d, &origin);
            return;
        }
        let due = match local_time(&date.text(), &time.text()) {
            Ok(v) => v,
            Err(e) => {
                error.set_text(e);
                return;
            }
        };
        let Some(buffer) = body.buffer() else {
            error.set_text("本文を読み取れません。");
            return;
        };
        let value = CreateReservation {
            id: match sodashitsu_domain::new_id() {
                Ok(v) => v,
                Err(_) => {
                    error.set_text("IDを作れませんでした。");
                    return;
                }
            },
            due_at_ms: due,
            title: title.text().to_string(),
            body: buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), true)
                .map(|v| v.to_string())
                .unwrap_or_default(),
        };
        if !value.valid() {
            error.set_text("見出しと本文を確認してください。");
            return;
        }
        let Some((operation, result)) = submit(&actions, Change::Create(value)) else {
            error.set_text("処理中です。");
            return;
        };
        wait_change(
            d,
            &origin,
            &error,
            operation,
            result,
            actions.clone(),
            active.clone(),
            None,
        );
    });
    let mapped = Cell::new(false);
    d.connect_map(move |dialog| {
        if !mapped.replace(true) {
            gtk::prelude::GtkWindowExt::set_focus(dialog, Some(&first));
            first.grab_focus();
        }
    });
    d.show_all();
}
fn confirm_remove(
    parent: &gtk::Window,
    origin: &gtk::Button,
    title: &str,
    id: Uuid,
    actions: mpsc::Sender<Action>,
    updates: watch::Receiver<Update>,
    fallback: FocusReturn,
) {
    let d = dialog(parent, "予約を削除");
    d.content_area().pack_start(
        &label(&format!("「{title}」を削除しますか？")),
        false,
        false,
        12,
    );
    let active = Rc::new(Cell::new(false));
    close_on_disconnect(&d, updates.clone(), active.clone());
    let error = label("");
    d.content_area().pack_start(&error, false, false, 0);
    d.add_button("キャンセル", gtk::ResponseType::Cancel);
    d.add_button("更新", gtk::ResponseType::Other(1));
    d.add_button("削除", gtk::ResponseType::Accept);
    let origin = origin.clone();
    d.connect_response(move |d, r| {
        if r == gtk::ResponseType::Other(2) {
            return;
        }
        if r == gtk::ResponseType::Other(1) {
            let _ = actions.try_send(Action::Refresh);
        } else if r == gtk::ResponseType::Accept {
            if let Some((operation, result)) = submit(&actions, Change::Remove(id)) {
                wait_change(
                    d,
                    &origin,
                    &error,
                    operation,
                    result,
                    actions.clone(),
                    active.clone(),
                    Some(fallback.clone()),
                );
            } else {
                error.set_text("処理中です。");
            }
        } else {
            d.close();
            fallback.clone().restore();
        }
    });
    d.show_all();
}
fn detail(
    parent: &gtk::Window,
    origin: &gtk::Button,
    title: &str,
    body: &str,
    id: Uuid,
    actions: mpsc::Sender<Action>,
    updates: watch::Receiver<Update>,
    fallback: FocusReturn,
) {
    let d = dialog(parent, title);
    let text = gtk::TextView::new();
    text.set_editable(false);
    text.set_cursor_visible(true);
    text.set_wrap_mode(gtk::WrapMode::WordChar);
    if let Some(buffer) = text.buffer() {
        buffer.set_text(body);
    }
    let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_size_request(420, 180);
    scroll.add(&text);
    d.content_area().pack_start(&scroll, true, true, 12);
    let active = Rc::new(Cell::new(false));
    close_on_disconnect(&d, updates.clone(), active.clone());
    let error = label("");
    d.content_area().pack_start(&error, false, false, 0);
    d.add_button("閉じる", gtk::ResponseType::Close);
    d.add_button("更新", gtk::ResponseType::Other(1));
    d.add_button("確認済みにする", gtk::ResponseType::Accept);
    d.set_response_sensitive(gtk::ResponseType::Accept, !updates.borrow().pending);
    let origin = origin.clone();
    let focus = text.clone();
    d.connect_response(move |d, r| {
        if r == gtk::ResponseType::Other(2) {
            return;
        }
        if r == gtk::ResponseType::Other(1) {
            let _ = actions.try_send(Action::Refresh);
        } else if r == gtk::ResponseType::Accept {
            if let Some((operation, result)) = submit(&actions, Change::Ack(id)) {
                wait_change(
                    d,
                    &origin,
                    &error,
                    operation,
                    result,
                    actions.clone(),
                    active.clone(),
                    Some(fallback.clone()),
                );
            } else {
                error.set_text("処理中です。");
            }
        } else {
            d.close();
            fallback.clone().restore();
        }
    });
    let mapped = Cell::new(false);
    d.connect_map(move |dialog| {
        if !mapped.replace(true) {
            gtk::prelude::GtkWindowExt::set_focus(dialog, Some(&focus));
            focus.grab_focus();
        }
    });
    d.show_all();
}
fn submit(
    actions: &mpsc::Sender<Action>,
    change: Change,
) -> Option<(Uuid, watch::Receiver<ChangeResult>)> {
    let operation = sodashitsu_domain::new_id().ok()?;
    let (reply, result) = watch::channel(ChangeResult::Saving);
    actions
        .try_send(Action::Modify(change, operation, reply))
        .ok()?;
    Some((operation, result))
}
fn wait_change(
    d: &gtk::Dialog,
    origin: &gtk::Button,
    error: &gtk::Label,
    operation: Uuid,
    mut result: watch::Receiver<ChangeResult>,
    actions: mpsc::Sender<Action>,
    active: Rc<Cell<bool>>,
    fallback: Option<FocusReturn>,
) {
    d.set_response_sensitive(gtk::ResponseType::Accept, false);
    let release = d
        .widget_for_response(gtk::ResponseType::Other(2))
        .unwrap_or_else(|| {
            let button = d.add_button("結果不明のまま一覧に戻る", gtk::ResponseType::Other(2));
            button.set_no_show_all(true);
            button
        });
    release.hide();
    error.set_text("保存中…");
    active.set(true);
    d.set_response_sensitive(gtk::ResponseType::Cancel, false);
    d.set_response_sensitive(gtk::ResponseType::Close, false);
    let close_active = active.clone();
    let delete_handler = d.connect_delete_event(move |_, _| {
        if close_active.get() {
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    let observation = Rc::new(Cell::new(None::<u64>));
    let handler_observation = observation.clone();
    let handler_active = active.clone();
    let handler_error = error.clone();
    let response_handler = d.connect_response(move |dialog, response| {
        if response != gtk::ResponseType::Other(2) || !handler_active.get() {
            return;
        }
        let Some(observed) = handler_observation.get() else {
            return;
        };
        let (reply, answer) = oneshot::channel();
        if actions
            .try_send(Action::ReleaseUnknown(operation, observed, reply))
            .is_err()
        {
            handler_error.set_text("現在の状態を確認できません。更新してください。");
            return;
        }
        dialog.set_response_sensitive(gtk::ResponseType::Other(2), false);
        let weak = dialog.downgrade();
        let error = handler_error.clone();
        glib::MainContext::default().spawn_local(async move {
            if !matches!(answer.await, Ok(true)) {
                error.set_text("現在の状態を確認できません。更新してください。");
                if let Some(dialog) = weak.upgrade() {
                    dialog.set_response_sensitive(gtk::ResponseType::Other(2), true);
                }
            }
        });
    });
    let weak = d.downgrade();
    let origin = origin.clone();
    let error = error.clone();
    glib::MainContext::default().spawn_local(async move {
        loop {
            let value = *result.borrow_and_update();
            let Some(dialog) = weak.upgrade() else {
                break;
            };
            match value {
                ChangeResult::Saved | ChangeResult::Released => {
                    active.set(false);
                    dialog.disconnect(delete_handler);
                    dialog.disconnect(response_handler);
                    dialog.close();
                    if let Some(fallback) = fallback {
                        fallback.restore();
                    } else if let Some(parent) = origin
                        .toplevel()
                        .and_then(|w| w.downcast::<gtk::Window>().ok())
                    {
                        gtk::prelude::GtkWindowExt::set_focus(&parent, Some(&origin));
                    }
                    break;
                }
                ChangeResult::Failed => {
                    active.set(false);
                    dialog.disconnect(delete_handler);
                    dialog.disconnect(response_handler);
                    release.hide();
                    error.set_text("保存できませんでした。接続と状態を確認してください。");
                    dialog.set_response_sensitive(gtk::ResponseType::Accept, true);
                    dialog.set_response_sensitive(gtk::ResponseType::Cancel, true);
                    dialog.set_response_sensitive(gtk::ResponseType::Close, true);
                    break;
                }
                ChangeResult::Unknown => {
                    observation.set(None);
                    release.hide();
                    error.set_text("結果不明です。現在の状態を読み直しています。");
                }
                ChangeResult::UnknownPresent(token) | ChangeResult::UnknownAbsent(token) => {
                    observation.set(Some(token));
                    dialog.set_modal(false);
                    error.set_text(if matches!(value, ChangeResult::UnknownPresent(_)) {
                        "結果不明です。対象は現在一覧にあります。"
                    } else {
                        "結果不明です。対象は現在一覧にありません。"
                    });
                    release.show();
                    dialog.set_response_sensitive(gtk::ResponseType::Other(2), true);
                }
                ChangeResult::Saving => {}
            }
            if result.changed().await.is_err() {
                break;
            }
        }
    });
}
