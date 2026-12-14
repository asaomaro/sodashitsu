mod draft;

use self::draft::{Draft, Reload, Save, Values};
use super::Worker;
use gtk::{gdk, glib, prelude::*};
use sodashitsu_desktop_assistant::{
    portrait_catalog::{ARTWORKS, Character},
    preferences::{Error, Preferences, Store},
    settings_voice::{self, Operation, ResultValue, Start, Update as VoiceUpdate},
};
use sodashitsu_protocol::voice_speakers::Speaker;
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    process::ExitCode,
    rc::Rc,
};
use tokio::sync::{mpsc, oneshot};

enum Request {
    Load(Reload),
    Save(Save),
    Close,
}
enum Update {
    Loaded(Reload, Result<Option<Preferences>, Error>),
    Saved(Save, Result<bool, Error>),
    Closed,
}

async fn work(
    store: Store,
    mut actions: mpsc::Receiver<Request>,
    updates: mpsc::UnboundedSender<Update>,
    mut stop: oneshot::Receiver<()>,
) {
    loop {
        let request =
            tokio::select! { biased; request = actions.recv() => request, _ = &mut stop => None };
        match request {
            Some(Request::Load(load)) => {
                let result = store.load().await;
                let _ = updates.send(Update::Loaded(load, result));
            }
            Some(Request::Save(save)) => {
                let result = store
                    .save(save.expected.clone(), save.candidate.clone())
                    .await
                    .map(|r| r.cleanup_incomplete);
                let _ = updates.send(Update::Saved(save, result));
            }
            Some(Request::Close) | None => break,
        }
    }
    let _ = updates.send(Update::Closed);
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
    let (commands, requests) = mpsc::channel(2);
    let (updates, receiver) = mpsc::unbounded_channel();
    let Ok(worker) = Worker::start("soda-settings", move |stop| {
        work(store, requests, updates, stop)
    }) else {
        eprintln!("could not start desktop settings worker");
        return ExitCode::from(1);
    };
    let (voice, voice_updates) = settings_voice::Owner::new();
    let ui = Ui::new(commands, voice);
    ui.connect(receiver, voice_updates);
    ui.load(false);
    ui.window.show_all();
    ui.url.grab_focus();
    let signals: Vec<_> = [nix::libc::SIGINT, nix::libc::SIGTERM]
        .into_iter()
        .map(|sig| {
            let weak = Rc::downgrade(&ui);
            glib::source::unix_signal_add_local(sig, move || {
                if let Some(ui) = weak.upgrade() {
                    ui.begin_close();
                }
                glib::ControlFlow::Continue
            })
        })
        .collect();
    gtk::main();
    for signal in signals {
        signal.remove();
    }
    if !worker.stop() || ui.failed_on_close.get() {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

struct Ui {
    window: gtk::Window,
    url: gtk::Entry,
    character: gtk::ComboBoxText,
    size: gtk::SpinButton,
    reduced: gtk::CheckButton,
    profile: gtk::Entry,
    speaker: gtk::ComboBoxText,
    enabled: gtk::CheckButton,
    muted: gtk::CheckButton,
    theme: gtk::ComboBoxText,
    window_layer: gtk::ComboBoxText,
    tray: gtk::CheckButton,
    status: gtk::Label,
    audio_status: gtk::Label,
    save: gtk::Button,
    reload: gtk::Button,
    cancel: gtk::Button,
    list: gtk::Button,
    preview: gtk::Button,
    stop: gtk::Button,
    inputs: gtk::Box,
    commands: mpsc::Sender<Request>,
    voice: settings_voice::Owner,
    draft: RefCell<Draft>,
    rendering: Cell<bool>,
    busy: Cell<bool>,
    blocked: Cell<bool>,
    discard_loading: Cell<bool>,
    pending_save: RefCell<Option<Save>>,
    active_store: Cell<Option<u64>>,
    next_id: Cell<u64>,
    voice_epoch: Cell<u64>,
    voice_id: Cell<Option<u64>>,
    voice_rows: RefCell<Vec<Speaker>>,
    default_speaker: Cell<Option<u32>>,
    chooser: RefCell<Option<gtk::FileChooserNative>>,
    dialog: RefCell<Option<gtk::Dialog>>,
    closing: Cell<bool>,
    store_closed: Cell<bool>,
    voice_closed: Cell<bool>,
    failed_on_close: Cell<bool>,
}

pub(super) fn apply_appearance(
    window: &gtk::Window,
    appearance: &sodashitsu_desktop_assistant::preferences::AppearancePreferences,
) {
    use sodashitsu_desktop_assistant::preferences::{DesktopTheme, WindowLayer};
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(appearance.theme == DesktopTheme::Dark);
    }
    window.set_keep_above(appearance.window_layer == WindowLayer::AlwaysOnTop);
}

fn named_label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_line_wrap(true);
    label
}
fn current_audio(active: Option<u64>, current_epoch: u64, id: u64, epoch: u64) -> bool {
    active == Some(id) && current_epoch == epoch
}
fn current_store(active: Option<u64>, id: u64) -> bool {
    active == Some(id)
}
fn labelled<T: IsA<gtk::Widget>>(layout: &gtk::Box, text: &str, widget: &T) {
    let label = named_label(text);
    label.set_mnemonic_widget(Some(widget));
    layout.pack_start(&label, false, false, 0);
    layout.pack_start(widget, false, false, 0);
    if let Some(accessible) = widget.as_ref().accessible() {
        accessible.set_name(text);
    }
}

impl Ui {
    fn new(commands: mpsc::Sender<Request>, voice: settings_voice::Owner) -> Rc<Self> {
        let window = gtk::Window::builder()
            .title("操舵室の設定")
            .default_width(520)
            .default_height(650)
            .build();
        let outer = gtk::Box::new(gtk::Orientation::Vertical, 8);
        outer.set_border_width(12);
        window.add(&outer);
        let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        outer.pack_start(&scroll, true, true, 0);
        let inputs = gtk::Box::new(gtk::Orientation::Vertical, 6);
        scroll.add(&inputs);
        let url = gtk::Entry::new();
        url.set_placeholder_text(Some("http://127.0.0.1:4400"));
        labelled(&inputs, "接続先URL", &url);
        let character = gtk::ComboBoxText::new();
        for (_, id, name) in ARTWORKS {
            character.append(Some(id), name);
        }
        labelled(&inputs, "立ち絵の素材", &character);
        let size = gtk::SpinButton::with_range(64.0, 512.0, 1.0);
        labelled(&inputs, "立ち絵のサイズ", &size);
        let reduced = gtk::CheckButton::with_label("動きを抑える");
        inputs.pack_start(&reduced, false, false, 0);
        let profile = gtk::Entry::new();
        labelled(&inputs, "音声プロファイル", &profile);
        let profile_actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let choose = gtk::Button::with_label("選ぶ…");
        let clear = gtk::Button::with_label("消す");
        profile_actions.pack_start(&choose, false, false, 0);
        profile_actions.pack_start(&clear, false, false, 0);
        inputs.pack_start(&profile_actions, false, false, 0);
        let speaker = gtk::ComboBoxText::new();
        labelled(&inputs, "話者", &speaker);
        let enabled = gtk::CheckButton::with_label("音声を有効にする");
        let muted = gtk::CheckButton::with_label("ミュート");
        inputs.pack_start(&enabled, false, false, 0);
        inputs.pack_start(&muted, false, false, 0);
        let theme = gtk::ComboBoxText::new();
        theme.append(Some("system"), "システム");
        theme.append(Some("light"), "ライト");
        theme.append(Some("dark"), "ダーク");
        labelled(&inputs, "デスクトップテーマ", &theme);
        let window_layer = gtk::ComboBoxText::new();
        window_layer.append(Some("normal"), "通常");
        window_layer.append(Some("always_on_top"), "常に手前");
        labelled(&inputs, "窓レイヤー", &window_layer);
        let tray = gtk::CheckButton::with_label("トレイに常駐する");
        if let Some(accessible) = tray.accessible() {
            accessible.set_name("トレイ常駐");
        }
        inputs.pack_start(&tray, false, false, 0);
        let audio = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let list = gtk::Button::with_label("話者一覧を取得");
        let preview = gtk::Button::with_label("試し聞き");
        let stop = gtk::Button::with_label("停止");
        for b in [&list, &preview, &stop] {
            audio.pack_start(b, false, false, 0);
        }
        inputs.pack_start(&audio, false, false, 0);
        let audio_status = named_label("");
        inputs.pack_start(&audio_status, false, false, 0);
        inputs.pack_start(
            &named_label("設定は次に開く窓へ適用されます。CLIの明示指定は保存値より優先します。"),
            false,
            false,
            0,
        );
        let status = named_label("");
        outer.pack_start(&status, false, false, 0);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let save = gtk::Button::with_label("保存");
        let reload = gtk::Button::with_label("再読込み");
        let cancel = gtk::Button::with_label("変更を取り消す");
        let close = gtk::Button::with_label("閉じる");
        for b in [&save, &reload, &cancel, &close] {
            actions.pack_start(b, false, false, 0);
        }
        outer.pack_start(&actions, false, false, 0);
        let ui = Rc::new(Self {
            window,
            url,
            character,
            size,
            reduced,
            profile,
            speaker,
            enabled,
            muted,
            theme,
            window_layer,
            tray,
            status,
            audio_status,
            save,
            reload,
            cancel,
            list,
            preview,
            stop,
            inputs,
            commands,
            voice,
            draft: RefCell::new(Draft::new()),
            rendering: Cell::new(false),
            busy: Cell::new(false),
            blocked: Cell::new(true),
            discard_loading: Cell::new(false),
            pending_save: RefCell::new(None),
            active_store: Cell::new(None),
            next_id: Cell::new(0),
            voice_epoch: Cell::new(0),
            voice_id: Cell::new(None),
            voice_rows: RefCell::new(Vec::new()),
            default_speaker: Cell::new(None),
            chooser: RefCell::new(None),
            dialog: RefCell::new(None),
            closing: Cell::new(false),
            store_closed: Cell::new(false),
            voice_closed: Cell::new(false),
            failed_on_close: Cell::new(false),
        });
        macro_rules! edited {
            ($widget:expr, $connect:ident) => {{
                let weak = Rc::downgrade(&ui);
                $widget.$connect(move |_| {
                    if let Some(ui) = weak.upgrade() {
                        ui.edited();
                    }
                });
            }};
        }
        edited!(ui.url, connect_changed);
        edited!(ui.character, connect_changed);
        edited!(ui.size, connect_value_changed);
        edited!(ui.reduced, connect_toggled);
        edited!(ui.profile, connect_changed);
        edited!(ui.speaker, connect_changed);
        edited!(ui.enabled, connect_toggled);
        edited!(ui.muted, connect_toggled);
        edited!(ui.theme, connect_changed);
        edited!(ui.window_layer, connect_changed);
        edited!(ui.tray, connect_toggled);
        let weak = Rc::downgrade(&ui);
        choose.connect_clicked(move |b| {
            if let Some(ui) = weak.upgrade() {
                ui.choose(b);
            }
        });
        let weak = Rc::downgrade(&ui);
        clear.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.profile.set_text("");
            }
        });
        let weak = Rc::downgrade(&ui);
        ui.save.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.save();
            }
        });
        let weak = Rc::downgrade(&ui);
        ui.reload.connect_clicked(move |b| {
            if let Some(ui) = weak.upgrade() {
                ui.reload_dialog(b);
            }
        });
        let weak = Rc::downgrade(&ui);
        ui.cancel.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.cancel();
            }
        });
        let weak = Rc::downgrade(&ui);
        ui.list.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.start_voice(Operation::Speakers);
            }
        });
        let weak = Rc::downgrade(&ui);
        ui.preview.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                let speaker = ui.draft.borrow().values.speaker.map(|v| v as u32);
                ui.start_voice(Operation::Preview { speaker });
            }
        });
        let weak = Rc::downgrade(&ui);
        ui.stop.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.invalidate_audio();
            }
        });
        let weak = Rc::downgrade(&ui);
        close.connect_clicked(move |b| {
            if let Some(ui) = weak.upgrade() {
                ui.close_dialog(b);
            }
        });
        let weak = Rc::downgrade(&ui);
        ui.window.connect_delete_event(move |_, _| {
            if let Some(ui) = weak.upgrade() {
                ui.close_dialog(&close);
            }
            glib::Propagation::Stop
        });
        let weak = Rc::downgrade(&ui);
        ui.window.connect_key_press_event(move |_, event| {
            if event.keyval() == gdk::keys::constants::Escape {
                if let Some(ui) = weak.upgrade() {
                    ui.close_dialog(&ui.cancel);
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        ui.controls();
        ui
    }

    fn id(&self) -> u64 {
        let id = self.next_id.get().wrapping_add(1);
        self.next_id.set(id);
        id
    }
    fn controls(&self) {
        let open = !self.closing.get();
        self.inputs
            .set_sensitive(open && !self.discard_loading.get());
        self.save
            .set_sensitive(open && !self.busy.get() && !self.blocked.get());
        self.reload.set_sensitive(open && !self.busy.get());
        self.cancel
            .set_sensitive(open && self.draft.borrow().ready && !self.discard_loading.get());
        self.list
            .set_sensitive(open && !self.voice_closed.get() && self.voice_id.get().is_none());
        self.preview
            .set_sensitive(open && !self.voice_closed.get() && self.voice_id.get().is_none());
        self.stop
            .set_sensitive(open && self.voice_id.get().is_some());
    }
    fn values(&self) -> Values {
        Values {
            url: self.url.text().to_string(),
            character: self
                .character
                .active_id()
                .and_then(|v| Character::parse(&v))
                .unwrap_or_default(),
            size: self.size.value_as_int(),
            reduced: self.reduced.is_active(),
            custom_material: self.draft.borrow().values.custom_material.clone(),
            profile: self.profile.text().to_string(),
            speaker: self.speaker.active_id().and_then(|v| v.parse().ok()),
            enabled: self.enabled.is_active(),
            muted: self.muted.is_active(),
            theme: self
                .theme
                .active_id()
                .and_then(|v| sodashitsu_desktop_assistant::preferences::DesktopTheme::parse(&v))
                .unwrap_or_default(),
            window_layer: self
                .window_layer
                .active_id()
                .and_then(|v| sodashitsu_desktop_assistant::preferences::WindowLayer::parse(&v))
                .unwrap_or_default(),
            tray_enabled: self.tray.is_active(),
        }
    }
    fn edited(&self) {
        if self.rendering.get() || self.closing.get() {
            return;
        }
        let mut values = self.values();
        let old_profile = self.draft.borrow().values.profile.clone();
        if values.profile != old_profile {
            values.speaker = None;
            self.voice_rows.borrow_mut().clear();
            self.default_speaker.set(None);
        }
        let profile_changed = values.profile != old_profile;
        let audio_changed = self.draft.borrow_mut().edit(values);
        if audio_changed {
            self.invalidate_audio();
        }
        if profile_changed {
            self.render_speakers();
        }
    }
    fn render(&self) {
        let values = self.draft.borrow().values.clone();
        self.rendering.set(true);
        if self.url.text().as_str() != values.url {
            self.url.set_text(&values.url);
        }
        let id = ARTWORKS
            .iter()
            .find(|(character, _, _)| *character == values.character)
            .map(|(_, id, _)| *id)
            .unwrap_or("captain-female");
        self.character.set_active_id(Some(id));
        self.size.set_value(values.size as f64);
        self.reduced.set_active(values.reduced);
        if self.profile.text().as_str() != values.profile {
            self.profile.set_text(&values.profile);
        }
        self.enabled.set_active(values.enabled);
        self.muted.set_active(values.muted);
        self.theme.set_active_id(Some(values.theme.as_str()));
        self.window_layer
            .set_active_id(Some(values.window_layer.as_str()));
        self.tray.set_active(values.tray_enabled);
        apply_appearance(
            &self.window,
            &sodashitsu_desktop_assistant::preferences::AppearancePreferences {
                theme: values.theme,
                window_layer: values.window_layer,
                tray_enabled: values.tray_enabled,
            },
        );
        self.render_speakers_inner(values.speaker);
        self.rendering.set(false);
        self.controls();
    }
    fn render_speakers(&self) {
        let selected = self.draft.borrow().values.speaker;
        self.rendering.set(true);
        self.render_speakers_inner(selected);
        self.rendering.set(false);
    }
    fn render_speakers_inner(&self, selected: Option<i32>) {
        self.speaker.remove_all();
        let rows = self.voice_rows.borrow();
        let default = self
            .default_speaker
            .get()
            .and_then(|id| rows.iter().find(|row| row.id == id));
        let label = default
            .map(|row| format!("プロファイルの既定（{}・{}）", row.name, row.style))
            .unwrap_or_else(|| "プロファイルの既定".into());
        self.speaker.append(Some("default"), &label);
        for row in rows.iter() {
            self.speaker.append(
                Some(&row.id.to_string()),
                &format!("{}・{}", row.name, row.style),
            );
        }
        if let Some(id) = selected {
            if !rows.iter().any(|row| row.id == id as u32) {
                self.speaker.append(
                    Some(&id.to_string()),
                    &format!("保存された話者 {id}（一覧未確認）"),
                );
            }
            self.speaker.set_active_id(Some(&id.to_string()));
        } else {
            self.speaker.set_active_id(Some("default"));
        }
    }
    fn invalidate_audio(&self) {
        let epoch = self.voice_epoch.get().wrapping_add(1);
        self.voice_epoch.set(epoch);
        self.voice.invalidate(epoch);
        if self.voice_id.get().is_some() {
            self.audio_status.set_text("音声を停止中です。");
        }
    }
    fn save(&self) {
        if self.busy.get() || self.blocked.get() || self.closing.get() {
            return;
        }
        let save = match self.draft.borrow().save(self.id()) {
            Ok(save) => save,
            Err(error) => {
                self.status.set_text(error);
                return;
            }
        };
        if self.commands.try_send(Request::Save(save.clone())).is_ok() {
            self.busy.set(true);
            self.active_store.set(Some(save.id));
            self.pending_save.replace(Some(save));
            self.status.set_text("保存中");
            self.controls();
        }
    }
    fn load(&self, keep: bool) {
        if self.busy.get() || self.closing.get() {
            return;
        }
        let load = self.draft.borrow().reload(self.id(), keep);
        let id = load.id;
        if self.commands.try_send(Request::Load(load)).is_ok() {
            self.busy.set(true);
            self.active_store.set(Some(id));
            self.discard_loading.set(!keep);
            self.status.set_text("読込み中");
            self.controls();
        }
    }
    fn cancel(&self) {
        if !self.draft.borrow().ready {
            return;
        }
        let before = self.draft.borrow().values.clone();
        let audio_changed = self.draft.borrow_mut().cancel();
        if before.profile != self.draft.borrow().values.profile {
            self.voice_rows.borrow_mut().clear();
            self.default_speaker.set(None);
        }
        if audio_changed {
            self.invalidate_audio();
        }
        self.render();
        self.status.set_text("変更を取り消しました。");
    }
    fn connect(
        self: &Rc<Self>,
        mut updates: mpsc::UnboundedReceiver<Update>,
        mut voice_updates: tokio::sync::watch::Receiver<VoiceUpdate>,
    ) {
        let owner = Rc::clone(self);
        glib::MainContext::default().spawn_local(async move {
            while let Some(update) = updates.recv().await {
                owner.store_update(update);
            }
            if owner.active_store.get().is_some() {
                owner.active_store.set(None);
                owner.busy.set(false);
                owner.blocked.set(true);
                if owner.closing.get() {
                    eprintln!("{}", error_message(Error::OutcomeUnknown));
                    owner.failed_on_close.set(true);
                } else {
                    owner.status.set_text(error_message(Error::OutcomeUnknown));
                    owner.controls();
                }
            }
            owner.store_closed.set(true);
            owner.finish_close();
        });
        let owner = Rc::clone(self);
        glib::MainContext::default().spawn_local(async move {
            loop {
                let changed = voice_updates.changed().await;
                let update = voice_updates.borrow_and_update().clone();
                owner.voice_update(update);
                if changed.is_err() {
                    owner.voice_closed.set(true);
                    if !owner.closing.get() {
                        owner.audio_status.set_text("音声処理が終了しました。");
                        owner.controls();
                    }
                    owner.finish_close();
                    break;
                }
            }
        });
    }
    fn store_update(&self, update: Update) {
        match update {
            Update::Closed => {
                self.store_closed.set(true);
                self.finish_close();
            }
            Update::Loaded(load, result) => {
                if !current_store(self.active_store.get(), load.id) {
                    return;
                }
                self.active_store.set(None);
                self.busy.set(false);
                self.discard_loading.set(false);
                match result {
                    Ok(latest) => {
                        let fresh = Values::from_preferences(&latest.clone().unwrap_or_default());
                        let before = self.draft.borrow().values.clone();
                        let conflicts = self.draft.borrow_mut().loaded(&load, latest);
                        if before.profile != self.draft.borrow().values.profile {
                            self.voice_rows.borrow_mut().clear();
                            self.default_speaker.set(None);
                        }
                        if !self.closing.get() {
                            self.blocked.set(false);
                            self.render();
                            self.status.set_text(if conflicts.is_empty() { "再読込みしました。" } else { "保存先でも変更された項目があります。最新値と草稿を確認して保存してください。" });
                            if !conflicts.is_empty() {
                                let details = conflicts
                                    .iter()
                                    .map(|name| format!("{}: {}", name, fresh.describe(name)))
                                    .collect::<Vec<_>>()
                                    .join("、");
                                self.status.set_text(&format!(
                                    "保存先の最新値: {details}。草稿を保持しています。"
                                ));
                            }
                        }
                    }
                    Err(error) => {
                        if !self.closing.get() {
                            self.status.set_text(error_message(error));
                            self.controls();
                        }
                    }
                }
            }
            Update::Saved(save, result) => {
                if !current_store(self.active_store.get(), save.id) {
                    return;
                }
                self.active_store.set(None);
                self.busy.set(false);
                self.pending_save.borrow_mut().take();
                match result {
                    Ok(cleanup) => {
                        self.draft.borrow_mut().saved(&save);
                        if !self.closing.get() {
                            self.blocked.set(false);
                            self.render();
                            self.status.set_text(if cleanup {
                                "保存しました。保存後の後片付けを確認できませんでした。"
                            } else {
                                "保存しました。"
                            });
                        } else if cleanup {
                            eprintln!("保存しました。後片付けを確認できませんでした。");
                        }
                    }
                    Err(error) => {
                        if matches!(
                            error,
                            Error::Conflict | Error::InvalidDocument | Error::OutcomeUnknown
                        ) {
                            self.blocked.set(true);
                        }
                        if self.closing.get() {
                            eprintln!("{}", error_message(error));
                            self.failed_on_close.set(true);
                        } else {
                            self.status.set_text(error_message(error));
                            self.controls();
                        }
                    }
                }
            }
        }
    }
    fn finish_close(&self) {
        if self.closing.get() && self.store_closed.get() && self.voice_closed.get() {
            gtk::main_quit();
        }
    }
    fn begin_close(&self) {
        if self.closing.replace(true) {
            return;
        }
        if let Some(dialog) = self.dialog.borrow_mut().take() {
            dialog.close();
        }
        if let Some(chooser) = self.chooser.borrow_mut().take() {
            chooser.destroy();
        }
        self.window.hide();
        self.invalidate_audio();
        self.voice.close();
        if self.commands.try_send(Request::Close).is_err() {
            self.failed_on_close.set(true);
            eprintln!("設定ワーカーを終了できませんでした。");
        }
        self.finish_close();
    }
    fn start_voice(&self, operation: Operation) {
        if self.closing.get() || self.voice_id.get().is_some() {
            return;
        }
        let values = self.draft.borrow().values.clone();
        if matches!(operation, Operation::Preview { .. }) && values.muted {
            self.audio_status
                .set_text("ミュートを解除してから試し聞きしてください。");
            return;
        }
        if values.profile.is_empty() {
            self.audio_status
                .set_text("音声プロファイルを選んでください。");
            return;
        }
        let id = self.id();
        let request = Start {
            id,
            epoch: self.voice_epoch.get(),
            profile: PathBuf::from(values.profile),
            operation,
        };
        if self.voice.start(request) {
            self.voice_id.set(Some(id));
            self.audio_status
                .set_text(if matches!(operation, Operation::Speakers) {
                    "話者一覧を取得中です。"
                } else {
                    "試し聞き中です。"
                });
            self.controls();
        }
    }
    fn voice_update(&self, update: VoiceUpdate) {
        match update {
            VoiceUpdate::Stopping { id, epoch, waiting }
                if self.voice_id.get() == Some(id)
                    && (epoch == self.voice_epoch.get() || self.closing.get()) =>
            {
                if !self.closing.get() {
                    self.audio_status.set_text(if waiting {
                        "音声の終了を確認しています。"
                    } else {
                        "音声を停止中です。"
                    });
                }
            }
            VoiceUpdate::Finished { id, epoch, result } => {
                let current = self.voice_id.get() == Some(id);
                let display = current_audio(self.voice_id.get(), self.voice_epoch.get(), id, epoch);
                self.voice.acknowledge(id, epoch);
                if current {
                    self.voice_id.set(None);
                }
                if display && !self.closing.get() {
                    match result {
                        Ok(ResultValue::Speakers {
                            default_speaker,
                            rows,
                        }) => {
                            let selected = self.draft.borrow().values.speaker;
                            let missing = selected
                                .is_some_and(|id| !rows.iter().any(|row| row.id == id as u32));
                            self.default_speaker.set(Some(default_speaker));
                            self.voice_rows.replace(rows);
                            self.render_speakers();
                            let missing_default = selected.is_none()
                                && !self
                                    .voice_rows
                                    .borrow()
                                    .iter()
                                    .any(|row| row.id == default_speaker);
                            self.audio_status.set_text(if missing {
                                "保存された話者が一覧にありません。選び直すか既定に戻してください。"
                            } else if missing_default {
                                "プロファイルの既定話者が一覧にありません。選び直してください。"
                            } else {
                                "話者一覧を取得しました。"
                            });
                        }
                        Ok(ResultValue::Preview) => {
                            self.audio_status.set_text("試し聞きが終わりました。")
                        }
                        Err(error) => self.audio_status.set_text(error),
                    }
                }
                if current && epoch != self.voice_epoch.get() && !self.closing.get() {
                    self.audio_status.set_text("音声を停止しました。");
                }
                if !self.closing.get() {
                    self.controls();
                }
            }
            VoiceUpdate::Closed => {}
            _ => {}
        }
    }
    fn choose(self: &Rc<Self>, origin: &gtk::Button) {
        if self.chooser.borrow().is_some() || self.dialog.borrow().is_some() || self.closing.get() {
            return;
        }
        let chooser = gtk::FileChooserNative::new(
            Some("音声プロファイルを選ぶ"),
            Some(&self.window),
            gtk::FileChooserAction::Open,
            Some("選ぶ"),
            Some("取消"),
        );
        chooser.set_local_only(true);
        chooser.set_modal(true);
        let weak = Rc::downgrade(self);
        let origin = origin.clone();
        chooser.connect_response(move |chooser, response| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if ui.closing.get() || ui.chooser.borrow().as_ref() != Some(chooser) {
                return;
            }
            ui.chooser.borrow_mut().take();
            let path = chooser.filename();
            chooser.destroy();
            if response == gtk::ResponseType::Accept {
                match path.and_then(|p| {
                    if p.is_absolute() {
                        p.into_os_string().into_string().ok()
                    } else {
                        None
                    }
                }) {
                    Some(path) => ui.profile.set_text(&path),
                    None => ui
                        .audio_status
                        .set_text("ローカルのUTF-8パスを選んでください。"),
                }
            }
            if ui.window.is_active() {
                origin.grab_focus();
            }
        });
        self.chooser.replace(Some(chooser.clone()));
        chooser.show();
    }
    fn ask(
        self: &Rc<Self>,
        title: &str,
        message: &str,
        buttons: &[(&str, gtk::ResponseType)],
        origin: &gtk::Button,
        callback: impl Fn(&Rc<Self>, gtk::ResponseType) + 'static,
    ) {
        if self.dialog.borrow().is_some() || self.chooser.borrow().is_some() || self.closing.get() {
            return;
        }
        let dialog = gtk::Dialog::with_buttons(
            Some(title),
            Some(&self.window),
            gtk::DialogFlags::MODAL | gtk::DialogFlags::DESTROY_WITH_PARENT,
            buttons,
        );
        dialog
            .content_area()
            .pack_start(&named_label(message), false, false, 12);
        let weak = Rc::downgrade(self);
        let origin = origin.clone();
        dialog.connect_response(move |dialog, response| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if ui.closing.get() || ui.dialog.borrow().as_ref() != Some(dialog) {
                return;
            }
            ui.dialog.borrow_mut().take();
            dialog.close();
            callback(&ui, response);
            if !ui.closing.get() && ui.window.is_active() {
                origin.grab_focus();
            }
        });
        self.dialog.replace(Some(dialog.clone()));
        dialog.show_all();
    }
    fn reload_dialog(self: &Rc<Self>, origin: &gtk::Button) {
        if self.busy.get() || self.closing.get() {
            return;
        }
        if !self.draft.borrow().dirty() {
            self.invalidate_audio();
            self.load(false);
            return;
        }
        self.ask(
            "再読込み",
            "編集中の変更をどうしますか？",
            &[
                ("変更を残して再読込み", gtk::ResponseType::Yes),
                ("破棄して再読込み", gtk::ResponseType::No),
                ("戻る", gtk::ResponseType::Cancel),
            ],
            origin,
            |ui, response| {
                if response == gtk::ResponseType::Yes || response == gtk::ResponseType::No {
                    ui.invalidate_audio();
                    ui.load(response == gtk::ResponseType::Yes);
                }
            },
        );
    }
    fn close_dialog(self: &Rc<Self>, origin: &gtk::Button) {
        if self.closing.get() {
            return;
        }
        let dirty = if let Some(save) = self.pending_save.borrow().as_ref() {
            self.draft
                .borrow()
                .dirty_against(&Values::from_preferences(&save.candidate))
                .into_iter()
                .any(|v| v)
        } else {
            self.draft.borrow().dirty()
        };
        if !dirty {
            self.begin_close();
            return;
        }
        self.ask(
            "未保存の変更",
            "変更は保存されません。",
            &[
                ("変更を破棄して閉じる", gtk::ResponseType::Accept),
                ("編集に戻る", gtk::ResponseType::Cancel),
            ],
            origin,
            |ui, response| {
                if response == gtk::ResponseType::Accept {
                    ui.begin_close();
                }
            },
        );
    }
}

fn error_message(error: Error) -> &'static str {
    match error {
        Error::Conflict => "別の窓で設定が変わりました。再読込みしてください。",
        Error::InvalidDocument => {
            "設定ファイルの形式を読み取れませんでした。再読込みしてください。"
        }
        Error::OutcomeUnknown => "保存結果を確認できません。再読込みしてください。",
        _ => "設定を読み書きできませんでした。",
    }
}
