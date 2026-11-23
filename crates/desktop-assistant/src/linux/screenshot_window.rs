use super::Worker;
use gtk::{gdk, gdk_pixbuf, glib, prelude::*};
use sodashitsu_desktop_assistant::screenshot::{
    self, Area, Choice, Error, Monitor, Pixels, encode_png,
};
use sodashitsu_persist::{
    self as persist, Kind, Stage, TargetEffect,
    atomic::{CommitMode, PreparedWrite},
    file::{DirectoryPolicy, ParentDir},
    operation::{OperationPool, Outcome},
};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    process::ExitCode,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::oneshot;

type Source = Monitor<gdk::Monitor>;

struct Listing {
    generation: u64,
    time: Instant,
    sources: Vec<Source>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Activity {
    Idle,
    Capturing,
    ChoosingPath,
    Saving,
}

struct Window {
    display: gdk::Display,
    capture_display: Result<gdk::Display, Error>,
    widget: gtk::Window,
    sources: gtk::ComboBoxText,
    refresh: gtk::Button,
    capture: gtk::Button,
    save: gtk::Button,
    discard: gtk::Button,
    status: gtk::Label,
    image: gtk::Image,
    listing: RefCell<Listing>,
    png: RefCell<Option<Arc<Vec<u8>>>>,
    chooser: RefCell<Option<gtk::FileChooserNative>>,
    activity: Cell<Activity>,
    closing: Cell<bool>,
    exit: Cell<ExitCode>,
}

pub(super) fn run() -> ExitCode {
    if gtk::init().is_err() {
        eprintln!("could not open the Linux desktop display");
        return ExitCode::from(1);
    }
    let Some(display) = gdk::Display::default() else {
        eprintln!("could not open the Linux desktop display");
        return ExitCode::from(1);
    };
    let window = Window::new(display);
    window.reload();
    window.widget.show_all();
    gtk::main();
    window.exit.get()
}

impl Window {
    fn new(display: gdk::Display) -> Rc<Self> {
        let widget = gtk::Window::new(gtk::WindowType::Toplevel);
        widget.set_title("操舵室のスクリーンショット");
        widget.set_position(gtk::WindowPosition::Center);
        widget.set_resizable(false);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
        content.set_border_width(18);
        let source_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let source_label = gtk::Label::new(Some("モニター"));
        let sources = gtk::ComboBoxText::new();
        source_label.set_mnemonic_widget(Some(&sources));
        let refresh = gtk::Button::with_label("一覧を更新");
        let capture = gtk::Button::with_label("取得");
        source_row.pack_start(&source_label, false, false, 0);
        source_row.pack_start(&sources, true, true, 0);
        source_row.pack_start(&refresh, false, false, 0);
        source_row.pack_start(&capture, false, false, 0);

        let image = gtk::Image::new();
        image.set_no_show_all(true);
        if let Some(accessible) = image.accessible() {
            accessible.set_name("取得画像のプレビュー");
        }
        let status = gtk::Label::new(None);
        status.set_xalign(0.0);
        status.set_line_wrap(true);

        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.set_halign(gtk::Align::End);
        let discard = gtk::Button::with_label("破棄");
        let save = gtk::Button::with_label("PNGを保存…");
        let close = gtk::Button::with_label("閉じる");
        actions.pack_start(&discard, false, false, 0);
        actions.pack_start(&save, false, false, 0);
        actions.pack_start(&close, false, false, 0);
        content.pack_start(&source_row, false, false, 0);
        content.pack_start(&image, false, false, 0);
        content.pack_start(&status, false, false, 0);
        content.pack_start(&actions, false, false, 0);
        widget.add(&content);

        let capture_display = capture_connection(&display);
        let state = Rc::new(Self {
            display,
            capture_display,
            widget,
            sources,
            refresh,
            capture,
            save,
            discard,
            status,
            image,
            listing: RefCell::new(Listing {
                generation: 0,
                time: Instant::now(),
                sources: Vec::new(),
            }),
            png: RefCell::new(None),
            chooser: RefCell::new(None),
            activity: Cell::new(Activity::Idle),
            closing: Cell::new(false),
            exit: Cell::new(ExitCode::SUCCESS),
        });
        for (button, handler) in [
            (&state.refresh, Self::reload as fn(&Rc<Self>)),
            (&state.capture, Self::begin_capture),
            (&state.save, Self::choose_path),
            (&state.discard, Self::discard),
            (&close, Self::close),
        ] {
            let weak = Rc::downgrade(&state);
            button.connect_clicked(move |_| {
                if let Some(state) = weak.upgrade() {
                    handler(&state);
                }
            });
        }
        let weak = Rc::downgrade(&state);
        state.widget.connect_delete_event(move |_, _| {
            if let Some(state) = weak.upgrade() {
                state.close();
            }
            glib::Propagation::Stop
        });
        state
    }

    fn idle(&self) -> bool {
        self.activity.get() == Activity::Idle && !self.closing.get()
    }

    fn controls(&self) {
        let enabled = self.idle();
        let x11 = self.capture_display.is_ok();
        let has_sources = !self.listing.borrow().sources.is_empty();
        let has_preview = self.png.borrow().is_some();
        self.sources.set_sensitive(enabled && has_sources);
        self.capture.set_sensitive(enabled && has_sources);
        self.refresh.set_sensitive(enabled && x11);
        self.discard.set_sensitive(enabled && has_preview);
        self.save.set_sensitive(enabled && has_preview);
    }

    fn reload(self: &Rc<Self>) {
        if !self.idle() {
            return;
        }
        let mut listing = self.listing.borrow_mut();
        listing.generation += 1;
        listing.time = Instant::now();
        listing.sources.clear();
        self.sources.remove_all();
        if let Ok(display) = &self.capture_display {
            for index in 0..display.n_monitors() {
                if let Some(monitor) = display.monitor(index) {
                    let source = source(monitor);
                    let model = source.identity.model();
                    let model = model.as_deref().unwrap_or("モニター");
                    let size = match source.area.pixels() {
                        Ok((w, h)) => format!("{w} × {h}"),
                        Err(_) => "取得範囲外".to_owned(),
                    };
                    self.sources
                        .append_text(&format!("{} · {model} · {size}", index + 1));
                    listing.sources.push(source);
                }
            }
        }
        let message = match self.capture_display {
            Err(error) => capture_message(error),
            Ok(_) if listing.sources.is_empty() => "取得できるモニターがありません。",
            Ok(_) => "モニターを選んで取得してください。",
        };
        self.status.set_text(message);
        if !listing.sources.is_empty() {
            self.sources.set_active(Some(0));
        }
        drop(listing);
        self.controls();
    }

    fn clear_preview(&self) {
        self.png.borrow_mut().take();
        self.image.clear();
        self.image.hide();
    }

    fn discard(self: &Rc<Self>) {
        if self.idle() {
            self.clear_preview();
            self.reload();
        }
    }

    fn begin_capture(self: &Rc<Self>) {
        if !self.idle() {
            return;
        }
        let listing = self.listing.borrow();
        let chosen = self
            .sources
            .active()
            .and_then(|index| listing.sources.get(index as usize));
        let Some(chosen) = chosen.cloned() else {
            return;
        };
        let choice = Choice::new(listing.time, listing.generation, chosen.clone());
        drop(listing);
        self.clear_preview();
        self.activity.set(Activity::Capturing);
        self.controls();
        self.widget.hide();
        // Wait for the native unmap, then let GTK dispatch pending display changes.
        self.display.sync();
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(state) = weak.upgrade().filter(|state| !state.closing.get()) {
                state.finish_capture(choice, chosen);
            }
        });
    }

    fn finish_capture(&self, mut choice: Choice<gdk::Monitor>, chosen: Source) {
        let image = self
            .read_choice(&mut choice, &chosen)
            .and_then(prepare_image);
        self.activity.set(Activity::Idle);
        match image {
            Ok((preview, png)) => {
                self.image.set_from_pixbuf(Some(&preview));
                self.image.show();
                self.png.replace(Some(Arc::new(png)));
                self.status.set_text("スクリーンショットを取得しました。");
            }
            Err(error) => self.status.set_text(capture_message(error)),
        }
        // A new acquisition requires a freshly listed choice.
        self.listing.borrow_mut().sources.clear();
        self.sources.remove_all();
        self.controls();
        self.widget.show();
    }

    fn read_choice(
        &self,
        choice: &mut Choice<gdk::Monitor>,
        chosen: &Source,
    ) -> Result<gdk_pixbuf::Pixbuf, Error> {
        let display = self.capture_display.as_ref().map_err(|error| *error)?;
        let x11 = display
            .downcast_ref::<gdkx11::X11Display>()
            .ok_or(Error::Read)?;
        // Serialize validation and the raw read against RandR clients. Only
        // the dedicated connection is used while the short server grab is held.
        x11.grab();
        let _grab = ServerGrab { x11, display };
        display.sync();
        while display.event().is_some() {}
        let current = (0..display.n_monitors())
            .filter_map(|index| display.monitor(index))
            .find(|monitor| *monitor == chosen.identity)
            .map(source)
            .filter(|source| source.area.scale == 1);
        let root = display.default_screen().root_window().ok_or(Error::Read)?;
        if root.scale_factor() != 1 {
            return Err(Error::Changed);
        }
        let (_, _, width, height) = root.geometry();
        choice.capture(
            display.type_().name(),
            (self.listing.borrow().generation, current.as_ref()),
            (width, height),
            Instant::now(),
            |area| read_monitor(x11, &root, (width, height), area),
        )
    }

    fn choose_path(self: &Rc<Self>) {
        if !self.idle() || self.png.borrow().is_none() {
            return;
        }
        let dialog = gtk::FileChooserNative::new(
            Some("スクリーンショットの保存"),
            Some(&self.widget),
            gtk::FileChooserAction::Save,
            Some("保存"),
            Some("取消"),
        );
        dialog.set_local_only(true);
        dialog.set_current_name("screenshot.png");
        dialog.set_modal(true);
        self.activity.set(Activity::ChoosingPath);
        self.controls();
        let weak = Rc::downgrade(self);
        dialog.connect_response(move |dialog, response| {
            if let Some(state) = weak.upgrade() {
                state.path_chosen(dialog, response);
            }
        });
        self.chooser.replace(Some(dialog.clone()));
        dialog.show();
    }

    fn path_chosen(self: &Rc<Self>, dialog: &gtk::FileChooserNative, response: gtk::ResponseType) {
        let mut current = self.chooser.borrow_mut();
        if current.as_ref() != Some(dialog) || self.closing.get() {
            return;
        }
        current.take();
        drop(current);
        let path = dialog.filename();
        dialog.destroy();
        self.activity.set(Activity::Idle);
        self.controls();
        if response == gtk::ResponseType::Accept {
            match path {
                Some(path) if path.is_absolute() => self.begin_save(path),
                _ => self.status.set_text("ローカルの保存先を選んでください。"),
            }
        }
    }

    fn begin_save(self: &Rc<Self>, path: PathBuf) {
        let Some(png) = self.png.borrow().clone() else {
            return;
        };
        let (complete, result) = oneshot::channel();
        let worker = Worker::start("soda-screenshot-save", move |_| async move {
            let _ = complete.send(save_png(path, png).await);
        });
        let Ok(worker) = worker else {
            self.status
                .set_text("PNGの保存処理を起動できませんでした。");
            return;
        };
        self.activity.set(Activity::Saving);
        self.controls();
        self.status.set_text("PNGを保存しています。");
        let state = Rc::clone(self);
        glib::MainContext::default().spawn_local(async move {
            let result = result
                .await
                .map_err(|_| SaveError::Unknown)
                .and_then(|result| result);
            let joined = worker.stop();
            state.finish_save(result, joined);
        });
    }

    fn finish_save(&self, result: Result<bool, SaveError>, joined: bool) {
        self.activity.set(Activity::Idle);
        let result = if joined {
            result
        } else {
            Err(SaveError::Unknown)
        };
        let message = match result {
            Ok(false) => "PNGを保存しました。",
            Ok(true) => "PNGを保存しました。保存後の後片付けを確認できませんでした。",
            Err(SaveError::Exists) => "同じ名前のファイルが既にあります。",
            Err(SaveError::Unavailable) => "選んだ場所にPNGを保存できませんでした。",
            Err(SaveError::Unknown) => "PNGの保存結果を確認できませんでした。",
        };
        self.status.set_text(message);
        self.controls();
        if self.closing.get() {
            if !matches!(result, Ok(false)) {
                eprintln!("{message}");
            }
            if result.is_err() {
                self.exit.set(ExitCode::from(1));
            }
            gtk::main_quit();
        }
    }

    fn close(self: &Rc<Self>) {
        if self.closing.replace(true) {
            return;
        }
        self.widget.hide();
        self.clear_preview();
        let chooser = self.chooser.borrow_mut().take();
        if let Some(chooser) = chooser {
            chooser.destroy();
        }
        if self.activity.get() != Activity::Saving {
            gtk::main_quit();
        }
    }
}

struct ServerGrab<'a> {
    x11: &'a gdkx11::X11Display,
    display: &'a gdk::Display,
}

impl Drop for ServerGrab<'_> {
    fn drop(&mut self) {
        self.x11.ungrab();
        self.display.flush();
    }
}

fn capture_connection(display: &gdk::Display) -> Result<gdk::Display, Error> {
    screenshot::x11_backend(display.type_().name())?;
    let connection = gdk::Display::open(&display.name())
        .and_then(|display| display.downcast::<gdkx11::X11Display>().ok())
        .ok_or(Error::Read)?;
    // A scaled GDK monitor truncates odd physical edges. Use a second
    // connection for pixel coordinates while the GUI keeps its native scale.
    connection.set_window_scale(1);
    Ok(connection.upcast())
}

fn source(identity: gdk::Monitor) -> Source {
    let geometry = identity.geometry();
    let area = Area {
        x: geometry.x(),
        y: geometry.y(),
        width: geometry.width(),
        height: geometry.height(),
        scale: identity.scale_factor(),
    };
    Monitor { identity, area }
}

fn read_monitor(
    display: &gdkx11::X11Display,
    root: &gdk::Window,
    root_size: (i32, i32),
    area: Area,
) -> Result<gdk_pixbuf::Pixbuf, Error> {
    let (width, height) = area.pixels()?;
    display.error_trap_push();
    let captured = physical_root_crop(root, root_size, area);
    if display.error_trap_pop() != 0 {
        return Err(Error::Read);
    }
    let pixbuf = captured?;
    if pixbuf.width() as u32 != width
        || pixbuf.height() as u32 != height
        || pixbuf.bits_per_sample() != 8
        || pixbuf.colorspace() != gdk_pixbuf::Colorspace::Rgb
    {
        return Err(Error::Pixels);
    }
    Ok(pixbuf)
}

fn prepare_image(pixbuf: gdk_pixbuf::Pixbuf) -> Result<(gdk_pixbuf::Pixbuf, Vec<u8>), Error> {
    let (width, height) = (pixbuf.width() as u32, pixbuf.height() as u32);
    let ratio = (640.0 / f64::from(width))
        .min(360.0 / f64::from(height))
        .min(1.0);
    let preview = pixbuf
        .scale_simple(
            (f64::from(width) * ratio).floor().max(1.0) as i32,
            (f64::from(height) * ratio).floor().max(1.0) as i32,
            gdk_pixbuf::InterpType::Bilinear,
        )
        .ok_or(Error::Pixels)?;
    let (stride, channels, bytes) = (
        pixbuf.rowstride() as usize,
        pixbuf.n_channels() as usize,
        pixbuf.read_pixel_bytes(),
    );
    drop(pixbuf);
    let png = encode_png(Pixels {
        width,
        height,
        stride,
        channels,
        bytes: &bytes,
    })?;
    Ok((preview, png))
}

fn physical_root_crop(
    root: &gdk::Window,
    (width, height): (i32, i32),
    area: Area,
) -> Result<gdk_pixbuf::Pixbuf, Error> {
    use cairo::ffi;
    use gdk::prelude::GdkContextExt;

    let context = cairo::Context::create_from_window(root);
    let original = context.target();
    if original.type_() != cairo::SurfaceType::Xlib {
        return Err(Error::Read);
    }
    // SAFETY: The original is a live Xlib Cairo surface for the verified root.
    // Its display and visual belong to the capture connection, which outlives
    // this read-only surface. Cairo returns one owned surface reference.
    let surface = unsafe {
        let original = original.to_raw_none();
        let display = ffi::cairo_xlib_surface_get_display(original);
        let drawable = ffi::cairo_xlib_surface_get_drawable(original);
        let visual = ffi::cairo_xlib_surface_get_visual(original);
        if display.is_null() || visual.is_null() || drawable == 0 {
            return Err(Error::Read);
        }
        let surface = ffi::cairo_xlib_surface_create(display, drawable, visual, width, height);
        cairo::Surface::from_raw_full(surface).map_err(|_| Error::Read)?
    };
    gdk::pixbuf_get_from_surface(&surface, area.x, area.y, area.width, area.height)
        .ok_or(Error::Read)
}

fn capture_message(error: Error) -> &'static str {
    match error {
        Error::Unsupported => "スクリーンショットの取得はX11で利用できます。",
        Error::Expired | Error::Changed | Error::Used => {
            "モニターの選択が失効しました。一覧を更新してください。"
        }
        Error::Bounds => "選んだモニターの取得範囲が上限外です。",
        Error::Read | Error::Pixels | Error::Encode => "スクリーンショットを取得できませんでした。",
        Error::PngLimit => "取得した画像がPNGの8 MiB上限を超えました。",
    }
}

#[derive(Debug, PartialEq, Eq)]
enum SaveError {
    Exists,
    Unavailable,
    Unknown,
}

async fn save_png(path: PathBuf, png: Arc<Vec<u8>>) -> Result<bool, SaveError> {
    let operation = OperationPool::new()
        .start(Duration::from_secs(10), move |context| {
            let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
                return Err(persist::Error::new(Kind::InvalidPath, Stage::Open));
            };
            let parent = ParentDir::open_with_policy(context, parent, DirectoryPolicy::project())?;
            PreparedWrite::prepare(context, &parent, Path::new(name), &png)?.commit_with_check(
                context,
                None,
                CommitMode::CreateOnly,
                || Ok(()),
            )
        })
        .map_err(|_| SaveError::Unavailable)?;
    let result = match operation.wait().await {
        Outcome::Finished(result) => result,
        Outcome::CommitInProgress(pending) => pending.wait().await,
        Outcome::Cancelled(cancel) | Outcome::TimedOut(cancel) => {
            let settlement = cancel.settled().await;
            return match settlement.effect {
                TargetEffect::Replaced => Ok(true),
                TargetEffect::Unknown => Err(SaveError::Unknown),
                TargetEffect::None => Err(SaveError::Unavailable),
            };
        }
    };
    match result {
        Ok(report) => Ok(report.cleanup_incomplete),
        Err(error) if error.effect == TargetEffect::Replaced => Ok(true),
        Err(error) if error.effect == TargetEffect::Unknown => Err(SaveError::Unknown),
        Err(error) if error.kind == Kind::ConditionChanged && error.stage == Stage::Commit => {
            Err(SaveError::Exists)
        }
        Err(_) => Err(SaveError::Unavailable),
    }
}
