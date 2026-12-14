use super::{
    Worker,
    portrait_window::{self, Artwork},
    session,
};
use gtk::{gdk, gio, glib, prelude::*};
use sodashitsu_desktop_assistant::{
    conversation::status::{self, Observation, Update},
    preferences::Store,
};
use sodashitsu_management_client::loopback::Loopback;
use std::{
    cell::{Cell, RefCell},
    ffi::OsStr,
    process::ExitCode,
    rc::Rc,
};
use tokio::sync::watch;

pub(super) fn run(
    artwork: &Artwork,
    size: i32,
    endpoint: Loopback,
    reduced_motion: bool,
    appearance: sodashitsu_desktop_assistant::preferences::AppearancePreferences,
) -> ExitCode {
    if gtk::init().is_err() {
        eprintln!("could not open the Linux desktop display");
        return ExitCode::from(1);
    }
    let Some(pixbuf) = portrait_window::portrait(artwork, size) else {
        eprintln!("could not load the built-in portrait");
        return ExitCode::from(1);
    };
    let (updates, display) = watch::channel(Update::default());
    let (diagnostics, diagnostic) = watch::channel("");
    let worker = match session() {
        Ok(session) => {
            let worker_diagnostics = diagnostics.clone();
            match Worker::start("soda-portrait", move |mut stopped| async move {
                let device = match Store::for_current_user() {
                    Ok(store) => store.device_id().await,
                    Err(_) => {
                        worker_diagnostics.send_replace("インストール ID を読み込めませんでした");
                        return;
                    }
                };
                let device = match device {
                    Ok(device) => device,
                    Err(_) => {
                        worker_diagnostics.send_replace("インストール ID を読み込めませんでした");
                        return;
                    }
                };
                if stopped.try_recv().is_ok() || updates.is_closed() {
                    return;
                }
                status::follow(endpoint, &session, device, updates, stopped).await;
            }) {
                Ok(worker) => Some(worker),
                Err(_) => {
                    diagnostics.send_replace("監視を開始できませんでした");
                    None
                }
            }
        }
        Err(_) => {
            updates.send_replace(Update {
                generation: 0,
                observation: Observation::AuthorizationRequired,
                get_succeeded: false,
            });
            None
        }
    };
    let (_window, _owner) = window(
        pixbuf,
        artwork.name(),
        endpoint,
        display,
        diagnostic,
        reduced_motion,
        &appearance,
    );
    gtk::main();
    if worker.is_some_and(|worker| !worker.stop()) {
        eprintln!("the portrait connection ended unexpectedly");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

fn label(observation: &Observation) -> String {
    match observation {
        Observation::Connecting => "接続中".into(),
        Observation::Disconnected => "接続が切断されました".into(),
        Observation::AuthorizationRequired => "認証が必要です".into(),
        Observation::Uncreated => "担当がいません".into(),
        Observation::Starting => "起動中".into(),
        Observation::Observing => "状態を確認中".into(),
        Observation::Ready(key) => format!("入力できます（担当 {}）", &key.actor.to_string()[..8]),
        Observation::Unavailable(key) => format!(
            "入力不可（作業中・確認待ちなど）（担当 {}）",
            &key.actor.to_string()[..8]
        ),
        Observation::Stopping => "停止中".into(),
        Observation::Stopped => "停止済み".into(),
        Observation::Changed => "対象が変わりました".into(),
        Observation::Unknown => "状態を確認できません".into(),
    }
}
fn animates(mapped: bool, reduced: bool, system: bool, update: &Update) -> bool {
    mapped
        && !reduced
        && system
        && update.get_succeeded
        && matches!(
            update.observation,
            Observation::Ready(_) | Observation::Unavailable(_)
        )
}
fn clamp(position: (i32, i32), size: (i32, i32), area: (i32, i32, i32, i32)) -> (i32, i32) {
    fn axis(pos: i32, size: i32, start: i32, length: i32) -> i32 {
        let (pos, size, start, length) = (
            i64::from(pos),
            i64::from(size.max(0)),
            i64::from(start),
            i64::from(length.max(0)),
        );
        let margin = ((length - size).max(0) / 2).min(16);
        let low = (start + margin).clamp(i32::MIN as i64, i32::MAX as i64);
        let high = (start + length - size - margin)
            .max(low)
            .clamp(low, i32::MAX as i64);
        pos.clamp(low, high) as i32
    }
    (
        axis(position.0, size.0, area.0, area.2),
        axis(position.1, size.1, area.1, area.3),
    )
}

fn configure_decision(
    old_size: (i32, i32),
    size: (i32, i32),
    old_pos: (i32, i32),
    pos: (i32, i32),
    monitor_changed: bool,
) -> (bool, bool, bool) {
    let resized = old_size != size;
    let moved = old_pos != pos;
    (
        resized || moved || monitor_changed,
        resized || monitor_changed,
        resized,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InitialPlacement {
    WaitingMap,
    WaitingAllocation,
    AwaitingTarget((i32, i32)),
    Done,
}

struct Owner {
    window: gtk::Window,
    area: gtk::DrawingArea,
    controls: gtk::Box,
    image_size: (i32, i32),
    requested_image: Cell<(i32, i32)>,
    last_size: Cell<(i32, i32)>,
    last_position: Cell<(i32, i32)>,
    state: gtk::Label,
    feedback: gtk::Label,
    motion_info: gtk::Label,
    open: gtk::Button,
    move_button: gtk::Button,
    move_controls: gtk::Box,
    reduced: gtk::ToggleButton,
    updates: watch::Receiver<Update>,
    endpoint: Loopback,
    alive: Cell<bool>,
    mapped: Cell<bool>,
    moving: Cell<Option<(i32, i32)>>,
    pending_move_end: Cell<Option<((i32, i32), (i32, i32))>>,
    tick: RefCell<Option<gtk::TickCallbackId>>,
    phase: Cell<f64>,
    last_frame: Cell<i64>,
    child: RefCell<Option<(gio::Subprocess, gio::Cancellable)>>,
    screen: gdk::Screen,
    monitor: RefCell<Option<(gdk::Monitor, glib::SignalHandlerId)>>,
    workarea_poll: RefCell<Option<glib::SourceId>>,
    workarea_cache: RefCell<Option<(gdk::Monitor, (i32, i32, i32, i32))>>,
    screen_signals: RefCell<Vec<glib::SignalHandlerId>>,
    settings: Option<gtk::Settings>,
    settings_signal: RefCell<Option<glib::SignalHandlerId>>,
    rgba: bool,
    initial_placement: Cell<InitialPlacement>,
}
impl Owner {
    fn update(&self) {
        let value = self.updates.borrow();
        self.state.set_text(&label(&value.observation));
        self.open
            .set_sensitive(value.get_succeeded && self.child.borrow().is_none());
    }
    fn animation(self: &Rc<Self>) {
        let system = self
            .settings
            .as_ref()
            .is_none_or(|s| s.is_gtk_enable_animations());
        let wanted = animates(
            self.mapped.get(),
            self.reduced.is_active(),
            system,
            &self.updates.borrow(),
        );
        if wanted && self.tick.borrow().is_none() {
            let weak = Rc::downgrade(self);
            let id = self.area.add_tick_callback(move |area, clock| {
                let Some(owner) = weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let time = clock.frame_time();
                if time - owner.last_frame.get() >= 50_000 {
                    owner.last_frame.set(time);
                    owner.phase.set(time as f64 / 1_000_000.0);
                    area.queue_draw();
                }
                glib::ControlFlow::Continue
            });
            *self.tick.borrow_mut() = Some(id);
        } else if !wanted {
            if let Some(id) = self.tick.borrow_mut().take() {
                id.remove();
            }
            self.phase.set(0.0);
            self.last_frame.set(0);
            self.area.queue_draw();
        }
        self.motion_info
            .set_text(if !system && !self.reduced.is_active() {
                "システム設定により動きを抑えています"
            } else {
                ""
            });
    }
    fn current_monitor(&self, position: Option<(i32, i32)>) -> Option<gdk::Monitor> {
        let display = gdk::Display::default()?;
        let pos = position.unwrap_or_else(|| self.window.position());
        let monitor = if position.is_some() {
            display.monitor_at_point(pos.0, pos.1)
        } else {
            self.window
                .window()
                .and_then(|w| display.monitor_at_window(&w))
        }
        .or_else(|| display.monitor_at_point(pos.0, pos.1))
        .or_else(|| display.primary_monitor());
        monitor
    }
    fn monitor_changed(&self, monitor: &gdk::Monitor) -> bool {
        self.monitor
            .borrow()
            .as_ref()
            .is_none_or(|(old, _)| old != monitor)
    }
    fn watch_monitor(self: &Rc<Self>, monitor: &gdk::Monitor) {
        if self.monitor_changed(monitor) {
            if let Some((old, id)) = self.monitor.borrow_mut().take() {
                old.disconnect(id);
            }
            let weak = Rc::downgrade(self);
            let id = monitor.connect_workarea_notify(move |_| {
                if let Some(owner) = weak.upgrade() {
                    owner.place(None);
                }
            });
            *self.monitor.borrow_mut() = Some((monitor.clone(), id));
        }
    }
    fn start_workarea_poll(self: &Rc<Self>) {
        if self.workarea_poll.borrow().is_some() {
            return;
        }
        self.workarea_cache.borrow_mut().take();
        let weak = Rc::downgrade(self);
        let id =
            glib::timeout_add_seconds_local(1, move || {
                let Some(owner) = weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                if !owner.alive.get() || !owner.mapped.get() {
                    return glib::ControlFlow::Break;
                }
                if let Some(monitor) = owner.current_monitor(None) {
                    let r = monitor.workarea();
                    let area = (r.x(), r.y(), r.width(), r.height());
                    let changed = owner.workarea_cache.borrow().as_ref().is_none_or(
                        |(old_monitor, old_area)| *old_monitor != monitor || *old_area != area,
                    );
                    if changed {
                        *owner.workarea_cache.borrow_mut() = Some((monitor, area));
                        owner.place(None);
                    }
                }
                glib::ControlFlow::Continue
            });
        *self.workarea_poll.borrow_mut() = Some(id);
    }
    fn stop_workarea_poll(&self) {
        if let Some(id) = self.workarea_poll.borrow_mut().take() {
            id.remove();
        }
        self.workarea_cache.borrow_mut().take();
    }
    fn place(self: &Rc<Self>, position: Option<(i32, i32)>) {
        if self.initial_placement.get() != InitialPlacement::Done
            || self.pending_move_end.get().is_some()
        {
            return;
        }
        self.place_sized(position, self.window.size());
    }
    fn place_sized(self: &Rc<Self>, position: Option<(i32, i32)>, size: (i32, i32)) {
        let pos = position.unwrap_or_else(|| self.window.position());
        let Some(monitor) = self.current_monitor(position) else {
            return;
        };
        self.watch_monitor(&monitor);
        self.fit_size(&monitor);
        let r = monitor.workarea();
        let area = (r.x(), r.y(), r.width(), r.height());
        let (x, y) = clamp(pos, size, area);
        self.window.move_(x, y);
    }
    fn initial_place(self: &Rc<Self>, size: (i32, i32)) {
        let Some(monitor) =
            gdk::Display::default().and_then(|d| d.primary_monitor().or_else(|| d.monitor(0)))
        else {
            return;
        };
        self.watch_monitor(&monitor);
        let r = monitor.workarea();
        let desired = (
            r.x()
                .saturating_add(r.width())
                .saturating_sub(size.0)
                .saturating_sub(16),
            r.y()
                .saturating_add(r.height())
                .saturating_sub(size.1)
                .saturating_sub(16),
        );
        let target = clamp(desired, size, (r.x(), r.y(), r.width(), r.height()));
        self.initial_placement
            .set(InitialPlacement::AwaitingTarget(target));
        self.window.move_(target.0, target.1);
    }
    fn fit_size(&self, monitor: &gdk::Monitor) -> bool {
        let r = monitor.workarea();
        // Reserve the controls' measured height first. The source pixbuf stays
        // unchanged; only its drawing allocation is reduced on a small monitor.
        let available_width = r.width().saturating_sub(32).max(1);
        let control_width = self
            .controls
            .preferred_width()
            .0
            .min(available_width)
            .max(1);
        let control_height = self.controls.preferred_height_for_width(control_width).1;
        let image_width = available_width.saturating_sub(16).max(1);
        let image_height = r
            .height()
            .saturating_sub(32)
            .saturating_sub(control_height)
            .saturating_sub(28)
            .max(1);
        let factor = (image_width as f64 / self.image_size.0 as f64)
            .min(image_height as f64 / self.image_size.1 as f64)
            .min(1.0);
        let image = (
            (self.image_size.0 as f64 * factor).floor().max(1.0) as i32,
            (self.image_size.1 as f64 * factor).floor().max(1.0) as i32,
        );
        if self.requested_image.replace(image) != image {
            self.area.set_size_request(image.0, image.1);
            self.window.resize(1, 1);
            true
        } else {
            false
        }
    }
    fn finish_move(self: &Rc<Self>, cancel: bool) {
        let old = self.moving.take();
        if old.is_none() {
            return;
        }
        let desired = if cancel {
            old.unwrap()
        } else {
            self.window.position()
        };
        self.pending_move_end
            .set(Some((desired, self.window.size())));
        self.move_controls.hide();
        self.move_button.show();
        self.feedback.set_text("");
        if let Some(monitor) = self.current_monitor(Some(desired)) {
            self.watch_monitor(&monitor);
            self.fit_size(&monitor);
            let width = self.window.preferred_width().1;
            let height = self.window.preferred_height_for_width(width).1;
            let current_size = self.window.size();
            if (width, height) == current_size {
                self.pending_move_end.set(None);
                self.place_sized(Some(desired), current_size);
            } else {
                self.window.resize(1, 1);
            }
        } else {
            self.pending_move_end.set(None);
        }
        if self.window.is_active() {
            self.move_button.grab_focus();
        }
    }
    fn launch(self: &Rc<Self>) {
        if !self.alive.get()
            || !self.updates.borrow().get_succeeded
            || self.child.borrow().is_some()
        {
            return;
        }
        let Ok(executable) = std::env::current_exe() else {
            self.feedback.set_text("会話ウィンドウを開けませんでした");
            return;
        };
        let url = format!("http://{}", self.endpoint.address());
        let argv = [
            executable.as_os_str(),
            OsStr::new("conversation"),
            OsStr::new("--url"),
            OsStr::new(&url),
        ];
        let launcher = gio::SubprocessLauncher::new(gio::SubprocessFlags::NONE);
        let Ok(child) = launcher.spawn(&argv) else {
            self.feedback.set_text("会話ウィンドウを開けませんでした");
            return;
        };
        let cancellable = gio::Cancellable::new();
        *self.child.borrow_mut() = Some((child.clone(), cancellable.clone()));
        self.update();
        self.feedback.set_text("会話ウィンドウを起動しました");
        let weak = Rc::downgrade(self);
        child.wait_check_async(Some(&cancellable), move |result| {
            if let Some(owner) = weak.upgrade()
                && owner.alive.get()
            {
                owner.child.borrow_mut().take();
                owner.update();
                if result.is_err() {
                    owner.feedback.set_text("会話ウィンドウを開けませんでした");
                }
            }
        });
    }
}

fn window(
    pixbuf: gtk::gdk_pixbuf::Pixbuf,
    name: &str,
    endpoint: Loopback,
    mut updates: watch::Receiver<Update>,
    mut diagnostics: watch::Receiver<&'static str>,
    reduced_motion: bool,
    appearance: &sodashitsu_desktop_assistant::preferences::AppearancePreferences,
) -> (gtk::Window, Rc<Owner>) {
    let window = gtk::Window::builder()
        .title("操舵室の立ち絵")
        .decorated(false)
        .resizable(false)
        .build();
    super::settings_window::apply_appearance(&window, appearance);
    window.set_focus_on_map(false);
    window.set_accept_focus(true);
    window.set_app_paintable(true);
    let screen = gtk::prelude::WidgetExt::screen(&window).expect("GTK screen");
    let visual = screen.rgba_visual();
    let rgba = visual.is_some();
    if let Some(visual) = visual.as_ref() {
        window.set_visual(Some(visual));
    }
    let layout = gtk::Box::new(gtk::Orientation::Vertical, 4);
    layout.set_border_width(8);
    let area = gtk::DrawingArea::new();
    area.set_size_request(pixbuf.width(), pixbuf.height());
    let image_size = (pixbuf.width(), pixbuf.height());
    if let Some(accessible) = area.accessible() {
        accessible.set_name(&format!("立ち絵 {name}"));
    }
    layout.pack_start(&area, false, false, 0);
    let controls = gtk::Box::new(gtk::Orientation::Vertical, 4);
    controls.set_border_width(8);
    controls.style_context().add_class("portrait-controls");
    let provider = gtk::CssProvider::new();
    let _ = provider.load_from_data(b".portrait-controls { background: #202632; color: #ffffff; border-radius: 6px; } .portrait-controls label { color: #ffffff; }");
    controls
        .style_context()
        .add_provider(&provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    let state = gtk::Label::new(None);
    state.set_line_wrap(true);
    state.set_max_width_chars(24);
    state.set_xalign(0.0);
    if let Some(accessible) = state.accessible() {
        accessible.set_name("立ち絵の状態");
    }
    controls.pack_start(&state, false, false, 0);
    let feedback = gtk::Label::new(None);
    feedback.set_line_wrap(true);
    feedback.set_max_width_chars(24);
    feedback.set_xalign(0.0);
    if let Some(accessible) = feedback.accessible() {
        accessible.set_name("立ち絵の操作案内");
    }
    controls.pack_start(&feedback, false, false, 0);
    let motion_info = gtk::Label::new(None);
    motion_info.set_xalign(0.0);
    motion_info.set_line_wrap(true);
    motion_info.set_max_width_chars(24);
    controls.pack_start(&motion_info, false, false, 0);
    let open = gtk::Button::with_label("会話を開く");
    let move_button = gtk::Button::with_label("移動");
    let reduced = gtk::ToggleButton::with_label("動きを抑える");
    reduced.set_active(reduced_motion);
    let close = gtk::Button::with_label("閉じる");
    controls.pack_start(&open, false, false, 0);
    controls.pack_start(&move_button, false, false, 0);
    let move_controls = gtk::Box::new(gtk::Orientation::Vertical, 4);
    move_controls.set_no_show_all(true);
    let handle = gtk::EventBox::new();
    handle.add_events(gdk::EventMask::BUTTON_PRESS_MASK);
    handle.add(&gtk::Label::new(Some("ここをドラッグして移動")));
    if let Some(accessible) = handle.accessible() {
        accessible.set_name("移動用ドラッグ領域");
    }
    let confirm = gtk::Button::with_label("位置を確定");
    let cancel = gtk::Button::with_label("移動を取り消す");
    move_controls.pack_start(&handle, false, false, 0);
    move_controls.pack_start(&confirm, false, false, 0);
    move_controls.pack_start(&cancel, false, false, 0);
    controls.pack_start(&move_controls, false, false, 0);
    controls.pack_start(&reduced, false, false, 0);
    controls.pack_start(&close, false, false, 0);
    layout.pack_start(&controls, false, false, 0);
    window.add(&layout);
    let settings = gtk::Settings::default();
    let owner = Rc::new(Owner {
        window: window.clone(),
        area: area.clone(),
        controls: controls.clone(),
        image_size,
        requested_image: Cell::new(image_size),
        last_size: Cell::new((0, 0)),
        last_position: Cell::new((0, 0)),
        state,
        feedback,
        motion_info,
        open: open.clone(),
        move_button: move_button.clone(),
        move_controls: move_controls.clone(),
        reduced: reduced.clone(),
        updates: updates.clone(),
        endpoint,
        alive: Cell::new(true),
        mapped: Cell::new(false),
        moving: Cell::new(None),
        pending_move_end: Cell::new(None),
        tick: RefCell::new(None),
        phase: Cell::new(0.0),
        last_frame: Cell::new(0),
        child: RefCell::new(None),
        screen: screen.clone(),
        monitor: RefCell::new(None),
        workarea_poll: RefCell::new(None),
        workarea_cache: RefCell::new(None),
        screen_signals: RefCell::new(Vec::new()),
        settings: settings.clone(),
        settings_signal: RefCell::new(None),
        rgba,
        initial_placement: Cell::new(InitialPlacement::WaitingMap),
    });
    let weak = Rc::downgrade(&owner);
    window.connect_draw(move |_, cr| {
        if let Some(owner) = weak.upgrade() {
            cr.set_operator(gtk::cairo::Operator::Source);
            if owner.rgba && owner.screen.is_composited() {
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
            } else {
                cr.set_source_rgb(0.12, 0.15, 0.2);
            }
            let _ = cr.paint();
            cr.set_operator(gtk::cairo::Operator::Over);
        }
        glib::Propagation::Proceed
    });
    let weak = Rc::downgrade(&owner);
    area.connect_draw(move |area, cr| {
        use gdk::prelude::GdkContextExt;
        if let Some(owner) = weak.upgrade() {
            let phase = owner.phase.get();
            let busy = matches!(
                owner.updates.borrow().observation,
                Observation::Unavailable(_)
            );
            let (offset, scale) = if phase == 0.0 {
                (0.0, 1.0)
            } else if busy {
                ((phase * 3.0).sin() * 3.0, 1.0 + (phase * 3.0).sin() * 0.015)
            } else {
                ((phase * 1.5).sin() * 3.0, 1.0)
            };
            let fit = (area.allocated_width() as f64 / pixbuf.width() as f64)
                .min(area.allocated_height() as f64 / pixbuf.height() as f64)
                .min(1.0);
            let _ = cr.save();
            cr.translate(
                area.allocated_width() as f64 / 2.0,
                area.allocated_height() as f64 / 2.0 + offset,
            );
            cr.scale(scale * fit, scale * fit);
            cr.set_source_pixbuf(
                &pixbuf,
                -(pixbuf.width() as f64) / 2.0,
                -(pixbuf.height() as f64) / 2.0,
            );
            let _ = cr.paint();
            let _ = cr.restore();
        }
        glib::Propagation::Proceed
    });
    let weak = Rc::downgrade(&owner);
    open.connect_clicked(move |_| {
        if let Some(o) = weak.upgrade() {
            o.launch();
        }
    });
    let weak = Rc::downgrade(&owner);
    reduced.connect_toggled(move |_| {
        if let Some(o) = weak.upgrade() {
            o.animation();
        }
    });
    let weak = Rc::downgrade(&owner);
    close.connect_clicked(move |_| {
        if let Some(o) = weak.upgrade() {
            o.window.close();
        }
    });
    let weak = Rc::downgrade(&owner);
    move_button.connect_clicked(move |_| {
        if let Some(o) = weak.upgrade() {
            o.initial_placement.set(InitialPlacement::Done);
            o.pending_move_end.set(None);
            o.moving.set(Some(o.window.position()));
            o.move_button.hide();
            o.move_controls.show();
            for child in o.move_controls.children() {
                child.show_all();
            }
            o.feedback
                .set_text("ドラッグまたは矢印で移動。Enter で確定、Escape で取消");
        }
    });
    let weak = Rc::downgrade(&owner);
    confirm.connect_clicked(move |_| {
        if let Some(o) = weak.upgrade() {
            o.finish_move(false);
        }
    });
    let weak = Rc::downgrade(&owner);
    cancel.connect_clicked(move |_| {
        if let Some(o) = weak.upgrade() {
            o.finish_move(true);
        }
    });
    let weak = Rc::downgrade(&owner);
    handle.connect_button_press_event(move |_, event| {
        if let Some(o) = weak.upgrade()
            && event.button() == 1
        {
            let (x, y) = event.root();
            o.window
                .begin_move_drag(1, x as i32, y as i32, event.time());
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    let weak = Rc::downgrade(&owner);
    window.connect_key_press_event(move |window, event| {
        let Some(o) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        let key = event.keyval();
        if o.moving.get().is_some() {
            if key == gdk::keys::constants::Escape {
                o.finish_move(true);
                return glib::Propagation::Stop;
            }
            if key == gdk::keys::constants::Return || key == gdk::keys::constants::KP_Enter {
                o.finish_move(false);
                return glib::Propagation::Stop;
            }
            let step = if event.state().contains(gdk::ModifierType::SHIFT_MASK) {
                1
            } else {
                10
            };
            let delta = if key == gdk::keys::constants::Left {
                (-step, 0)
            } else if key == gdk::keys::constants::Right {
                (step, 0)
            } else if key == gdk::keys::constants::Up {
                (0, -step)
            } else if key == gdk::keys::constants::Down {
                (0, step)
            } else {
                return glib::Propagation::Proceed;
            };
            let (x, y) = window.position();
            o.place(Some((x.saturating_add(delta.0), y.saturating_add(delta.1))));
            return glib::Propagation::Stop;
        }
        if key == gdk::keys::constants::Escape {
            window.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    let weak = Rc::downgrade(&owner);
    window.connect_map_event(move |_, _| {
        if let Some(o) = weak.upgrade() {
            o.mapped.set(true);
            o.start_workarea_poll();
            if o.initial_placement.get() == InitialPlacement::WaitingMap {
                if let Some(monitor) = gdk::Display::default()
                    .and_then(|d| d.primary_monitor().or_else(|| d.monitor(0)))
                {
                    o.watch_monitor(&monitor);
                    if o.fit_size(&monitor) {
                        o.initial_placement.set(InitialPlacement::WaitingAllocation);
                    } else {
                        o.initial_place(o.window.size());
                    }
                }
            } else if o.initial_placement.get() == InitialPlacement::Done {
                o.place(None);
            }
            o.animation();
        }
        glib::Propagation::Proceed
    });
    let weak = Rc::downgrade(&owner);
    window.connect_size_allocate(move |_, allocation| {
        if let Some(o) = weak.upgrade()
            && o.mapped.get()
            && o.initial_placement.get() == InitialPlacement::WaitingAllocation
        {
            o.initial_place((allocation.width(), allocation.height()));
        }
    });
    let weak = Rc::downgrade(&owner);
    window.connect_configure_event(move |_, event| {
        if let Some(o) = weak.upgrade() {
            let (width, height) = event.size();
            let size = (
                width.min(i32::MAX as u32) as i32,
                height.min(i32::MAX as u32) as i32,
            );
            let pos = event.position();
            match o.initial_placement.get() {
                InitialPlacement::AwaitingTarget(target) if pos == target => {
                    o.initial_placement.set(InitialPlacement::Done);
                    o.last_size.set(size);
                    o.last_position.set(pos);
                    return false;
                }
                InitialPlacement::Done => {}
                _ => return false,
            }
            if let Some((desired, old_size)) = o.pending_move_end.get() {
                if size != old_size {
                    o.pending_move_end.set(None);
                    o.last_size.set(size);
                    o.last_position.set(pos);
                    o.place_sized(Some(desired), size);
                }
                return false;
            }
            // Inspect the current monitor on every configure, including an
            // unchanged geometry event after the display topology changed.
            if let Some(monitor) = o.current_monitor(None) {
                let changed = o.monitor_changed(&monitor);
                let (refresh, fit, reclamp) = configure_decision(
                    o.last_size.replace(size),
                    size,
                    o.last_position.replace(pos),
                    pos,
                    changed,
                );
                if refresh {
                    o.watch_monitor(&monitor);
                }
                if fit && !reclamp {
                    o.fit_size(&monitor);
                }
                if reclamp {
                    o.place(None);
                }
            }
        }
        false
    });
    let weak = Rc::downgrade(&owner);
    window.connect_unmap_event(move |_, _| {
        if let Some(o) = weak.upgrade() {
            o.mapped.set(false);
            o.stop_workarea_poll();
            o.animation();
        }
        glib::Propagation::Proceed
    });
    for id in {
        let weak = Rc::downgrade(&owner);
        let a = screen.connect_monitors_changed(move |_| {
            if let Some(o) = weak.upgrade() {
                o.place(None);
            }
        });
        let weak = Rc::downgrade(&owner);
        let b = screen.connect_size_changed(move |_| {
            if let Some(o) = weak.upgrade() {
                o.place(None);
            }
        });
        let weak = Rc::downgrade(&owner);
        let c = screen.connect_composited_changed(move |_| {
            if let Some(o) = weak.upgrade() {
                o.window.queue_draw();
            }
        });
        [a, b, c]
    } {
        owner.screen_signals.borrow_mut().push(id);
    }
    if let Some(settings) = settings {
        let weak = Rc::downgrade(&owner);
        let id = settings.connect_gtk_enable_animations_notify(move |_| {
            if let Some(o) = weak.upgrade() {
                o.animation();
            }
        });
        *owner.settings_signal.borrow_mut() = Some(id);
    }
    owner.update();
    window.show_all();
    move_controls.hide();
    let watcher_owner = Rc::downgrade(&owner);
    let watcher = glib::MainContext::default().spawn_local(async move {
        while updates.changed().await.is_ok() {
            updates.borrow_and_update();
            if let Some(owner) = watcher_owner.upgrade() {
                owner.update();
                owner.animation();
            } else {
                break;
            }
        }
    });
    owner.feedback.set_text(*diagnostics.borrow_and_update());
    let weak = Rc::downgrade(&owner);
    let diagnostic_watcher = glib::MainContext::default().spawn_local(async move {
        while diagnostics.changed().await.is_ok() {
            if let Some(o) = weak.upgrade() {
                o.feedback.set_text(*diagnostics.borrow_and_update());
            }
        }
    });
    let weak = Rc::downgrade(&owner);
    window.connect_destroy(move |_| {
        watcher.abort();
        diagnostic_watcher.abort();
        let Some(owner) = weak.upgrade() else {
            gtk::main_quit();
            return;
        };
        owner.alive.set(false);
        owner.stop_workarea_poll();
        if let Some(id) = owner.tick.borrow_mut().take() {
            id.remove();
        }
        if let Some((_, cancel)) = owner.child.borrow_mut().take() {
            cancel.cancel();
        }
        if let Some((monitor, id)) = owner.monitor.borrow_mut().take() {
            monitor.disconnect(id);
        }
        for id in owner.screen_signals.borrow_mut().drain(..) {
            owner.screen.disconnect(id);
        }
        if let Some(id) = owner.settings_signal.borrow_mut().take()
            && let Some(settings) = &owner.settings
        {
            settings.disconnect(id);
        }
        gtk::main_quit();
    });
    (window, owner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;
    #[test]
    fn configure_refreshes_monitor_on_move_without_reclamping() {
        assert_eq!(
            configure_decision((200, 300), (200, 300), (1, 2), (3, 4), false),
            (true, false, false)
        );
        assert_eq!(
            configure_decision((200, 300), (200, 300), (1, 2), (3, 4), true),
            (true, true, false)
        );
        assert_eq!(
            configure_decision((200, 300), (200, 300), (1, 2), (1, 2), true),
            (true, true, false)
        );
        assert_eq!(
            configure_decision((200, 300), (201, 300), (1, 2), (1, 2), false),
            (true, true, true)
        );
        assert_eq!(
            configure_decision((200, 300), (200, 300), (1, 2), (1, 2), false),
            (false, false, false)
        );
    }
    #[test]
    fn workarea_clamps_negative_coordinates_and_oversized_windows() {
        assert_eq!(
            clamp((-2000, -20), (200, 200), (-1000, 0, 1000, 800)),
            (-984, 16)
        );
        assert_eq!(clamp((500, 500), (1200, 1000), (0, 0, 800, 600)), (0, 0));
        assert_eq!(clamp((900, 700), (200, 100), (0, 0, 1000, 800)), (784, 684));
        assert_eq!(
            clamp(
                (i32::MAX, i32::MAX),
                (1, 1),
                (i32::MAX - 2, i32::MAX - 2, i32::MAX, i32::MAX)
            ),
            (i32::MAX, i32::MAX)
        );
        assert_eq!(
            clamp(
                (i32::MIN, i32::MIN),
                (i32::MAX, i32::MAX),
                (i32::MIN, i32::MIN, 1, 1)
            ),
            (i32::MIN, i32::MIN)
        );
    }
    #[test]
    fn animation_requires_confirmed_actor_and_every_motion_permission() {
        let key = status::TargetKey {
            boot: Uuid::from_u128(1),
            revision: Uuid::from_u128(2),
            run: Uuid::from_u128(3),
            actor: Uuid::from_u128(4),
        };
        let update = Update {
            generation: 1,
            observation: Observation::Ready(key),
            get_succeeded: true,
        };
        assert!(animates(true, false, true, &update));
        assert!(!animates(false, false, true, &update));
        assert!(!animates(true, true, true, &update));
        assert!(!animates(true, false, false, &update));
        let mut unconfirmed = update;
        unconfirmed.get_succeeded = false;
        assert!(!animates(true, false, true, &unconfirmed));
    }
}
