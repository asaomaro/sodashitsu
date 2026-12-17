use super::{USAGE, Worker, endpoint, load_preferences, session};
use gtk::{gdk, glib, pango, prelude::*};
use sodashitsu_desktop_assistant::terminal_panel::{
    self, Command, CursorShape, KeyInput, Modifiers, RenderColor, ResizeRequest, Target,
    TerminalSnapshot, Underline, View, encode_key, encode_paste,
};
use sodashitsu_management_client::loopback::Loopback;
use sodashitsu_protocol::pane_invocation::parse_id;
use std::{
    cell::{Cell, RefCell},
    process::ExitCode,
    rc::Rc,
    sync::Arc,
};
use tokio::sync::{mpsc, watch};

const PADDING: f64 = 6.0;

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
            let slot = match pair[0].as_str() {
                "--url" => &mut url,
                "--workspace" => &mut workspace,
                "--pane" => &mut pane,
                "--run" => &mut run,
                _ => return Err(USAGE),
            };
            if slot.replace(pair[1].as_str()).is_some() {
                return Err(USAGE);
            }
        }
        let id = |value: Option<&str>| {
            parse_id(value.ok_or(USAGE)?).ok_or("expected canonical non-nil target UUIDs")
        };
        let target = Target {
            workspace_id: id(workspace)?,
            pane_id: id(pane)?,
            run_id: id(run)?,
        };
        Ok(Self {
            endpoint: endpoint(url)?,
            target,
        })
    }
}

pub(super) fn run(args: &[String]) -> ExitCode {
    let (options, session) =
        match Options::parse(args).and_then(|options| Ok((options, session()?))) {
            Ok(parsed) => parsed,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::from(2);
            }
        };
    if gtk::init().is_err() {
        eprintln!("could not open the Linux desktop display");
        return ExitCode::from(1);
    }
    let appearance = load_preferences().unwrap_or_default().appearance;
    let (updates, display) = watch::channel(View::Connecting);
    let (commands, requests) = mpsc::channel(64);
    let worker_endpoint = options.endpoint;
    let target = options.target;
    let worker = match Worker::start("soda-terminal-panel", move |stop| async move {
        terminal_panel::follow(worker_endpoint, &session, target, updates, requests, stop).await;
    }) {
        Ok(worker) => worker,
        Err(_) => {
            eprintln!("could not start the desktop terminal connection");
            return ExitCode::from(1);
        }
    };
    let _window = build_window(display, commands, &appearance);
    gtk::main();
    if !worker.stop() {
        eprintln!("the desktop terminal connection ended unexpectedly");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

struct TerminalState {
    commands: mpsc::Sender<Command>,
    area: gtk::DrawingArea,
    status: gtk::Label,
    view: RefCell<View>,
    scroll_offset: Cell<usize>,
    cell_size: Cell<(f64, f64)>,
    last_resize: Cell<Option<(u16, u16)>>,
}

impl TerminalState {
    fn send_input(&self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        if !matches!(*self.view.borrow(), View::Connected(_)) {
            return;
        }
        self.scroll_offset.set(0);
        let _ = self.commands.try_send(Command::Input(bytes));
    }

    fn paste_from_clipboard(&self) {
        let clipboard = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
        let Some(text) = clipboard.wait_for_text() else {
            return;
        };
        let bracketed = self.view.borrow().input_modes().bracketed_paste;
        let bytes = encode_paste(text.as_str(), bracketed);
        self.send_input(bytes);
    }

    fn adjust_scroll(&self, delta: isize) {
        let max_scroll = self
            .view
            .borrow()
            .snapshot()
            .map(|s| s.max_scroll_offset())
            .unwrap_or(0);
        let current = self.scroll_offset.get();
        let next = if delta >= 0 {
            current.saturating_add(delta as usize).min(max_scroll)
        } else {
            current.saturating_sub(delta.unsigned_abs())
        };
        if next != current {
            self.scroll_offset.set(next);
            self.area.queue_draw();
        }
    }

    fn apply_view(&self, view: View) {
        let status_text = match &view {
            View::Connecting => "接続中…".to_owned(),
            View::Connected(snap) => {
                if snap.title.is_empty() {
                    format!("接続済み ({}x{})", snap.cols, snap.rows)
                } else {
                    format!("接続済み ({}x{}) — {}", snap.cols, snap.rows, snap.title)
                }
            }
            View::Exited { code: Some(c), .. } => format!("終了 (コード {c})"),
            View::Exited { code: None, .. } => "終了しました".to_owned(),
            View::StaleRun => "対象の実行は終了または変更されました".to_owned(),
            View::AuthorizationRequired => "認証が必要です".to_owned(),
            View::Disconnected(reason) => reason.clone(),
        };
        self.status.set_label(&status_text);
        if let Some(snap) = view.snapshot() {
            let max_scroll = snap.max_scroll_offset();
            if self.scroll_offset.get() > max_scroll {
                self.scroll_offset.set(max_scroll);
            }
            if let Some(acc) = self.area.accessible() {
                let plain = snap.visible_plain_text(self.scroll_offset.get());
                let safe = if plain.contains('\0') {
                    plain.replace('\0', "\u{fffd}")
                } else {
                    plain
                };
                acc.set_description(&safe);
            }
        }
        *self.view.borrow_mut() = view;
        self.area.queue_draw();
    }
}

fn measure_cell(area: &gtk::DrawingArea) -> (f64, f64) {
    let font = pango::FontDescription::from_string("Monospace 11");
    let ctx = area.pango_context();
    let metrics = ctx.metrics(Some(&font), None);
    let w = (f64::from(metrics.approximate_char_width()) / f64::from(pango::SCALE))
        .ceil()
        .max(7.0);
    let h = (f64::from(metrics.ascent() + metrics.descent()) / f64::from(pango::SCALE))
        .ceil()
        .max(14.0);
    (w, h)
}

fn rgb_f64(rgb: [u8; 3]) -> (f64, f64, f64) {
    (
        f64::from(rgb[0]) / 255.0,
        f64::from(rgb[1]) / 255.0,
        f64::from(rgb[2]) / 255.0,
    )
}

fn draw_snapshot(
    area: &gtk::DrawingArea,
    cr: &gtk::cairo::Context,
    snap: &Arc<TerminalSnapshot>,
    scroll_offset: usize,
    cell_w: f64,
    cell_h: f64,
) {
    let default_bg = snap.resolve_color(RenderColor::Background);
    let (bg_r, bg_g, bg_b) = rgb_f64(default_bg);
    cr.set_source_rgb(bg_r, bg_g, bg_b);
    let _ = cr.paint();

    let style_ctx = area.style_context();
    let base_font = pango::FontDescription::from_string("Monospace 11");
    let visible = snap.visible_lines(scroll_offset);

    for (row_idx, row) in visible.iter().enumerate() {
        let y = PADDING + (row_idx as f64) * cell_h;
        for (col, width, text, style) in row.cell_entries() {
            if width == 0 {
                continue;
            }
            let x = PADDING + (col as f64) * cell_w;
            let cell_span_w = cell_w * f64::from(width);
            let mut fg = snap.resolve_color(style.foreground);
            let mut bg = snap.resolve_color(style.background);
            if style.inverse {
                std::mem::swap(&mut fg, &mut bg);
            }
            if bg != default_bg {
                let (r, g, b) = rgb_f64(bg);
                cr.set_source_rgb(r, g, b);
                cr.rectangle(x, y, cell_span_w, cell_h);
                let _ = cr.fill();
            }
            if !style.hidden && !text.is_empty() && text != " " {
                let layout = area.create_pango_layout(Some(text));
                let mut font = base_font.clone();
                if style.bold {
                    font.set_weight(pango::Weight::Bold);
                }
                if style.italic {
                    font.set_style(pango::Style::Italic);
                }
                layout.set_font_description(Some(&font));

                let attrs = pango::AttrList::new();
                let fg_eff = if style.dim {
                    [
                        ((u16::from(fg[0]) * 2) / 3) as u8,
                        ((u16::from(fg[1]) * 2) / 3) as u8,
                        ((u16::from(fg[2]) * 2) / 3) as u8,
                    ]
                } else {
                    fg
                };
                attrs.insert(pango::AttrColor::new_foreground(
                    u16::from(fg_eff[0]) * 257,
                    u16::from(fg_eff[1]) * 257,
                    u16::from(fg_eff[2]) * 257,
                ));
                if style.underline != Underline::None {
                    let ul = match style.underline {
                        Underline::Double => pango::Underline::Double,
                        Underline::Curly => pango::Underline::Error,
                        _ => pango::Underline::Single,
                    };
                    attrs.insert(pango::AttrInt::new_underline(ul));
                }
                if style.strikethrough {
                    attrs.insert(pango::AttrInt::new_strikethrough(true));
                }
                layout.set_attributes(Some(&attrs));
                gtk::render_layout(&style_ctx, cr, x, y, &layout);
            }
        }
    }

    if scroll_offset == 0 && snap.cursor.visible && snap.cursor.shape != CursorShape::Hidden {
        let (cx, cy) = snap.cursor_pos;
        if cx < snap.cols && cy < snap.rows {
            let x = PADDING + (cx as f64) * cell_w;
            let y = PADDING + (cy as f64) * cell_h;
            let (r, g, b) = rgb_f64(snap.resolve_color(RenderColor::Cursor));
            cr.set_source_rgba(r, g, b, 0.7);
            match snap.cursor.shape {
                CursorShape::Block => {
                    cr.rectangle(x, y, cell_w, cell_h);
                    let _ = cr.fill();
                }
                CursorShape::HollowBlock => {
                    cr.set_line_width(1.5);
                    cr.rectangle(x + 0.75, y + 0.75, cell_w - 1.5, cell_h - 1.5);
                    let _ = cr.stroke();
                }
                CursorShape::Beam => {
                    cr.rectangle(x, y, 2.0, cell_h);
                    let _ = cr.fill();
                }
                CursorShape::Underline => {
                    cr.rectangle(x, y + cell_h - 2.0, cell_w, 2.0);
                    let _ = cr.fill();
                }
                CursorShape::Hidden => {}
            }
        }
    }
}

fn translate_special_key(keyval: gdk::keys::Key) -> Option<KeyInput> {
    use gdk::keys::constants as k;
    match keyval {
        k::Return | k::KP_Enter | k::ISO_Enter => Some(KeyInput::Enter),
        k::BackSpace => Some(KeyInput::Backspace),
        k::Tab | k::KP_Tab => Some(KeyInput::Tab),
        k::ISO_Left_Tab => Some(KeyInput::BackTab),
        k::Escape => Some(KeyInput::Escape),
        k::Up | k::KP_Up => Some(KeyInput::Up),
        k::Down | k::KP_Down => Some(KeyInput::Down),
        k::Left | k::KP_Left => Some(KeyInput::Left),
        k::Right | k::KP_Right => Some(KeyInput::Right),
        k::Home | k::KP_Home => Some(KeyInput::Home),
        k::End | k::KP_End => Some(KeyInput::End),
        k::Page_Up | k::KP_Page_Up => Some(KeyInput::PageUp),
        k::Page_Down | k::KP_Page_Down => Some(KeyInput::PageDown),
        k::Insert | k::KP_Insert => Some(KeyInput::Insert),
        k::Delete | k::KP_Delete => Some(KeyInput::Delete),
        k::F1 => Some(KeyInput::F(1)),
        k::F2 => Some(KeyInput::F(2)),
        k::F3 => Some(KeyInput::F(3)),
        k::F4 => Some(KeyInput::F(4)),
        k::F5 => Some(KeyInput::F(5)),
        k::F6 => Some(KeyInput::F(6)),
        k::F7 => Some(KeyInput::F(7)),
        k::F8 => Some(KeyInput::F(8)),
        k::F9 => Some(KeyInput::F(9)),
        k::F10 => Some(KeyInput::F(10)),
        k::F11 => Some(KeyInput::F(11)),
        k::F12 => Some(KeyInput::F(12)),
        _ => None,
    }
}

fn build_window(
    mut updates: watch::Receiver<View>,
    commands: mpsc::Sender<Command>,
    appearance: &sodashitsu_desktop_assistant::preferences::AppearancePreferences,
) -> gtk::Window {
    let window = gtk::Window::builder()
        .title("操舵室の端末")
        .default_width(900)
        .default_height(560)
        .build();
    super::settings_window::apply_appearance(&window, appearance);

    let layout = gtk::Box::new(gtk::Orientation::Vertical, 4);
    layout.set_border_width(6);
    window.add(&layout);

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let status = gtk::Label::new(Some("接続中…"));
    status.set_xalign(0.0);
    status.set_selectable(true);
    if let Some(acc) = status.accessible() {
        acc.set_name("端末状態");
    }
    let paste_btn = gtk::Button::with_label("貼り付け");
    if let Some(acc) = paste_btn.accessible() {
        acc.set_name("貼り付け");
    }
    let close_btn = gtk::Button::with_label("閉じる");
    if let Some(acc) = close_btn.accessible() {
        acc.set_name("閉じる");
    }
    header.pack_start(&status, true, true, 0);
    header.pack_end(&close_btn, false, false, 0);
    header.pack_end(&paste_btn, false, false, 0);
    layout.pack_start(&header, false, false, 0);

    let area = gtk::DrawingArea::new();
    area.set_can_focus(true);
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.add_events(
        gdk::EventMask::KEY_PRESS_MASK
            | gdk::EventMask::KEY_RELEASE_MASK
            | gdk::EventMask::BUTTON_PRESS_MASK
            | gdk::EventMask::SCROLL_MASK
            | gdk::EventMask::FOCUS_CHANGE_MASK,
    );
    if let Some(acc) = area.accessible() {
        acc.set_name("端末画面");
    }
    layout.pack_start(&area, true, true, 0);

    let cell_size = measure_cell(&area);
    let state = Rc::new(TerminalState {
        commands,
        area: area.clone(),
        status,
        view: RefCell::new(View::Connecting),
        scroll_offset: Cell::new(0),
        cell_size: Cell::new(cell_size),
        last_resize: Cell::new(None),
    });

    // IME context for native Japanese/UTF-8 composition & commit.
    let im_context = gtk::IMMulticontext::new();
    {
        let state = Rc::clone(&state);
        im_context.connect_commit(move |_, text| {
            state.send_input(text.as_bytes().to_vec());
        });
    }
    {
        let im = im_context.clone();
        area.connect_realize(move |widget| {
            im.set_client_window(widget.window().as_ref());
        });
    }
    {
        let im = im_context.clone();
        area.connect_focus_in_event(move |_, _| {
            im.focus_in();
            glib::Propagation::Proceed
        });
    }
    {
        let im = im_context.clone();
        area.connect_focus_out_event(move |_, _| {
            im.focus_out();
            glib::Propagation::Proceed
        });
    }

    {
        let state = Rc::clone(&state);
        area.connect_draw(move |widget, cr| {
            let (cell_w, cell_h) = state.cell_size.get();
            let view = state.view.borrow();
            if let Some(snap) = view.snapshot() {
                draw_snapshot(widget, cr, snap, state.scroll_offset.get(), cell_w, cell_h);
            } else {
                cr.set_source_rgb(0.05, 0.07, 0.09);
                let _ = cr.paint();
            }
            glib::Propagation::Proceed
        });
    }

    {
        let state = Rc::clone(&state);
        area.connect_size_allocate(move |widget, alloc| {
            let (cell_w, cell_h) = measure_cell(widget);
            state.cell_size.set((cell_w, cell_h));
            let usable_w = (f64::from(alloc.width()) - PADDING * 2.0).max(cell_w * 2.0);
            let usable_h = (f64::from(alloc.height()) - PADDING * 2.0).max(cell_h);
            let cols = (usable_w / cell_w).floor() as u16;
            let rows = (usable_h / cell_h).floor() as u16;
            let req = ResizeRequest::clamped(
                cols,
                rows,
                u16::try_from(alloc.width().max(0)).unwrap_or(u16::MAX),
                u16::try_from(alloc.height().max(0)).unwrap_or(u16::MAX),
            );
            if state.last_resize.get() != Some((req.cols, req.rows)) {
                state.last_resize.set(Some((req.cols, req.rows)));
                let _ = state.commands.try_send(Command::Resize(req));
            }
        });
    }

    area.connect_button_press_event(|widget, _| {
        widget.grab_focus();
        glib::Propagation::Proceed
    });

    {
        let state = Rc::clone(&state);
        area.connect_scroll_event(move |_, event| {
            match event.direction() {
                gdk::ScrollDirection::Up => state.adjust_scroll(3),
                gdk::ScrollDirection::Down => state.adjust_scroll(-3),
                gdk::ScrollDirection::Smooth => {
                    let (_, dy) = event.delta();
                    if dy < 0.0 {
                        state.adjust_scroll(3);
                    } else if dy > 0.0 {
                        state.adjust_scroll(-3);
                    }
                }
                _ => {}
            }
            glib::Propagation::Stop
        });
    }

    {
        let state = Rc::clone(&state);
        let im = im_context.clone();
        area.connect_key_press_event(move |_, event| {
            let mod_state = event.state();
            let mods = Modifiers {
                ctrl: mod_state.contains(gdk::ModifierType::CONTROL_MASK),
                alt: mod_state.contains(gdk::ModifierType::MOD1_MASK),
                shift: mod_state.contains(gdk::ModifierType::SHIFT_MASK),
            };
            let keyval = event.keyval();

            // Ctrl+Shift+V: paste from clipboard
            if mods.ctrl
                && mods.shift
                && matches!(keyval, gdk::keys::constants::V | gdk::keys::constants::v)
            {
                state.paste_from_clipboard();
                return glib::Propagation::Stop;
            }

            // Shift+PageUp / Shift+PageDown: scrollback navigation
            if mods.shift && !mods.ctrl && !mods.alt {
                if matches!(
                    keyval,
                    gdk::keys::constants::Page_Up | gdk::keys::constants::KP_Page_Up
                ) {
                    state.adjust_scroll(10);
                    return glib::Propagation::Stop;
                }
                if matches!(
                    keyval,
                    gdk::keys::constants::Page_Down | gdk::keys::constants::KP_Page_Down
                ) {
                    state.adjust_scroll(-10);
                    return glib::Propagation::Stop;
                }
            }

            let modes = state.view.borrow().input_modes();
            if let Some(special) = translate_special_key(keyval) {
                if let Some(bytes) = encode_key(special, mods, modes) {
                    state.send_input(bytes);
                }
                return glib::Propagation::Stop;
            }

            if (mods.ctrl || mods.alt)
                && let Some(ch) = keyval.to_unicode()
                && let Some(bytes) = encode_key(KeyInput::Char(ch), mods, modes)
            {
                state.send_input(bytes);
                return glib::Propagation::Stop;
            }

            if im.filter_keypress(event) {
                return glib::Propagation::Stop;
            }

            if let Some(ch) = keyval.to_unicode()
                && let Some(bytes) = encode_key(KeyInput::Char(ch), mods, modes)
            {
                state.send_input(bytes);
                return glib::Propagation::Stop;
            }

            glib::Propagation::Proceed
        });
    }

    {
        let state = Rc::clone(&state);
        paste_btn.connect_clicked(move |_| {
            state.paste_from_clipboard();
            state.area.grab_focus();
        });
    }

    {
        let target = window.downgrade();
        close_btn.connect_clicked(move |_| {
            if let Some(w) = target.upgrade() {
                w.close();
            }
        });
    }

    let initial = updates.borrow_and_update().clone();
    state.apply_view(initial);
    window.show_all();
    area.grab_focus();

    let watcher_state = Rc::clone(&state);
    let watcher = glib::MainContext::default().spawn_local(async move {
        while updates.changed().await.is_ok() {
            let view = updates.borrow_and_update().clone();
            watcher_state.apply_view(view);
        }
    });

    window.connect_destroy(move |_| {
        watcher.abort();
        gtk::main_quit();
    });

    window
}
