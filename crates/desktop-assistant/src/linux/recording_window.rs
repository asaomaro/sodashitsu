//! Linux GTK3 native audio recording window (`soda-desktop-assistant record [--output PATH]`).

use gtk::{glib, prelude::*};
use sodashitsu_desktop_assistant::audio_recording::{
    self, DEFAULT_DURATION_MS, DeviceInfo, RecordControl, RecordError, RecordOutcome,
    RecordingBuffer, encode_wav_pcm16_mono, save_wav_exclusive,
};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    process::ExitCode,
    rc::Rc,
    sync::mpsc,
    thread,
    time::Duration,
};

const WINDOW_TITLE: &str = "操舵室の録音";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Idle,
    Recording,
    Reviewing,
}

struct WorkerState {
    control: RecordControl,
    rx: mpsc::Receiver<Result<RecordOutcome, RecordError>>,
    handle: Option<thread::JoinHandle<()>>,
}

struct Window {
    widget: gtk::Window,
    device_box: gtk::ComboBoxText,
    start_btn: gtk::Button,
    stop_btn: gtk::Button,
    cancel_btn: gtk::Button,
    save_btn: gtk::Button,
    close_btn: gtk::Button,
    status_lbl: gtk::Label,
    review_lbl: gtk::Label,
    devices: RefCell<Vec<DeviceInfo>>,
    phase: Cell<Phase>,
    worker: RefCell<Option<WorkerState>>,
    captured: RefCell<Option<RecordingBuffer>>,
    fixed_output: Option<PathBuf>,
    exit: Cell<ExitCode>,
}

fn parse_record_args(args: &[String]) -> Result<Option<PathBuf>, &'static str> {
    match args {
        [] => Ok(None),
        [flag, path] if flag == "--output" => {
            if path.trim().is_empty() || path.contains('\0') {
                return Err("invalid --output path");
            }
            Ok(Some(PathBuf::from(path)))
        }
        _ => Err("Usage: soda-desktop-assistant record [--output PATH]"),
    }
}

pub(super) fn run(args: &[String]) -> ExitCode {
    if args == ["--help"] || args == ["-h"] {
        println!("Usage: soda-desktop-assistant record [--output PATH]");
        return ExitCode::SUCCESS;
    }
    let fixed_output = match parse_record_args(args) {
        Ok(p) => p,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };
    if gtk::init().is_err() {
        eprintln!("could not open the Linux desktop display");
        return ExitCode::from(1);
    }

    let widget = gtk::Window::new(gtk::WindowType::Toplevel);
    widget.set_title(WINDOW_TITLE);
    widget.set_default_size(460, 260);
    widget.set_border_width(12);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let dev_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let dev_lbl = gtk::Label::new(Some("録音デバイス:"));
    let device_box = gtk::ComboBoxText::new();
    device_box.set_hexpand(true);
    if let Some(acc) = device_box.accessible() {
        acc.set_name("デバイス");
    }
    dev_row.pack_start(&dev_lbl, false, false, 0);
    dev_row.pack_start(&device_box, true, true, 0);

    let status_lbl = gtk::Label::new(Some("待機中"));
    status_lbl.set_xalign(0.0);
    status_lbl.set_line_wrap(true);
    if let Some(acc) = status_lbl.accessible() {
        acc.set_name("録音状態");
    }

    let review_lbl = gtk::Label::new(Some("録音データなし"));
    review_lbl.set_xalign(0.0);
    review_lbl.set_line_wrap(true);
    if let Some(acc) = review_lbl.accessible() {
        acc.set_name("録音確認");
    }

    let btn_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let start_btn = gtk::Button::with_label("録音開始");
    let stop_btn = gtk::Button::with_label("停止");
    let cancel_btn = gtk::Button::with_label("取消");
    let save_btn = gtk::Button::with_label("保存");
    let close_btn = gtk::Button::with_label("閉じる");
    for btn in [&start_btn, &stop_btn, &cancel_btn, &save_btn, &close_btn] {
        btn_row.pack_start(btn, true, true, 0);
    }

    root.pack_start(&dev_row, false, false, 0);
    root.pack_start(&status_lbl, false, false, 4);
    root.pack_start(&review_lbl, false, false, 4);
    root.pack_end(&btn_row, false, false, 0);
    widget.add(&root);

    let win = Rc::new(Window {
        widget: widget.clone(),
        device_box,
        start_btn,
        stop_btn,
        cancel_btn,
        save_btn,
        close_btn,
        status_lbl,
        review_lbl,
        devices: RefCell::new(Vec::new()),
        phase: Cell::new(Phase::Idle),
        worker: RefCell::new(None),
        captured: RefCell::new(None),
        fixed_output,
        exit: Cell::new(ExitCode::SUCCESS),
    });

    win.populate_devices();
    win.sync_buttons();

    {
        let w = Rc::clone(&win);
        win.start_btn.connect_clicked(move |_| w.on_start());
    }
    {
        let w = Rc::clone(&win);
        win.stop_btn.connect_clicked(move |_| w.on_stop());
    }
    {
        let w = Rc::clone(&win);
        win.cancel_btn.connect_clicked(move |_| w.on_cancel());
    }
    {
        let w = Rc::clone(&win);
        win.save_btn.connect_clicked(move |_| w.on_save());
    }
    {
        let w = Rc::clone(&win);
        win.close_btn.connect_clicked(move |_| w.on_close());
    }
    {
        let w = Rc::clone(&win);
        win.widget.connect_delete_event(move |_, _| {
            w.on_close();
            glib::Propagation::Stop
        });
    }

    {
        let w = Rc::clone(&win);
        glib::timeout_add_local(Duration::from_millis(50), move || {
            w.poll_worker();
            glib::ControlFlow::Continue
        });
    }

    win.widget.show_all();
    gtk::main();
    win.exit.get()
}

impl Window {
    fn populate_devices(&self) {
        self.device_box.remove_all();
        match audio_recording::list_devices() {
            Ok(list) => {
                for dev in &list {
                    self.device_box
                        .append(Some(&dev.index.to_string()), &dev.name);
                }
                if !list.is_empty() {
                    self.device_box.set_active(Some(0));
                }
                *self.devices.borrow_mut() = list;
                self.status_lbl.set_text("待機中");
            }
            Err(err) => {
                self.devices.borrow_mut().clear();
                self.status_lbl
                    .set_text(&format!("録音デバイス未検出: {}", err.message()));
            }
        }
    }

    fn sync_buttons(&self) {
        let phase = self.phase.get();
        let has_dev = !self.devices.borrow().is_empty();
        self.device_box
            .set_sensitive(phase == Phase::Idle && has_dev);
        self.start_btn
            .set_sensitive(phase == Phase::Idle && has_dev);
        self.stop_btn.set_sensitive(phase == Phase::Recording);
        self.cancel_btn
            .set_sensitive(phase == Phase::Recording || phase == Phase::Reviewing);
        self.save_btn
            .set_sensitive(phase == Phase::Reviewing && self.captured.borrow().is_some());
    }

    fn selected_device(&self) -> Option<u32> {
        self.device_box
            .active_id()
            .and_then(|id| id.as_str().parse::<u32>().ok())
    }

    fn on_start(&self) {
        if self.phase.get() != Phase::Idle {
            return;
        }
        let dev = self.selected_device();
        let control = RecordControl::new();
        let ctl_worker = control.clone();
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let res = audio_recording::record_pcm(
                dev,
                Duration::from_millis(DEFAULT_DURATION_MS),
                &ctl_worker,
            );
            let _ = tx.send(res);
        });
        *self.captured.borrow_mut() = None;
        *self.worker.borrow_mut() = Some(WorkerState {
            control,
            rx,
            handle: Some(handle),
        });
        self.phase.set(Phase::Recording);
        self.status_lbl.set_text("録音中...");
        self.review_lbl.set_text("録音中（停止で確認、取消で破棄）");
        self.sync_buttons();
    }

    fn on_stop(&self) {
        if self.phase.get() != Phase::Recording {
            return;
        }
        if let Some(worker) = self.worker.borrow().as_ref() {
            worker.control.request_stop();
        }
        self.status_lbl.set_text("停止中...");
    }

    fn on_cancel(&self) {
        match self.phase.get() {
            Phase::Recording => {
                if let Some(worker) = self.worker.borrow().as_ref() {
                    worker.control.request_cancel();
                }
                self.status_lbl.set_text("取消中...");
            }
            Phase::Reviewing => {
                *self.captured.borrow_mut() = None;
                self.phase.set(Phase::Idle);
                self.status_lbl.set_text("取消しました（待機中）");
                self.review_lbl.set_text("録音データなし");
                self.sync_buttons();
            }
            Phase::Idle => {}
        }
    }

    fn poll_worker(&self) {
        let finished = {
            let borrow = self.worker.borrow();
            match borrow.as_ref() {
                Some(w) => match w.rx.try_recv() {
                    Ok(res) => Some(res),
                    Err(mpsc::TryRecvError::Empty) => None,
                    Err(mpsc::TryRecvError::Disconnected) => Some(Err(RecordError::Failed(
                        "録音スレッドが中断されました".into(),
                    ))),
                },
                None => None,
            }
        };
        let Some(result) = finished else {
            return;
        };
        if let Some(mut w) = self.worker.borrow_mut().take() {
            if let Some(h) = w.handle.take() {
                let _ = h.join();
            }
        }
        match result {
            Ok(RecordOutcome::Cancelled) => {
                *self.captured.borrow_mut() = None;
                self.phase.set(Phase::Idle);
                self.status_lbl.set_text("取消しました（待機中）");
                self.review_lbl.set_text("録音データなし");
            }
            Ok(RecordOutcome::Stopped(buf)) | Ok(RecordOutcome::Completed(buf)) => {
                let sum = buf.summary();
                *self.captured.borrow_mut() = Some(buf);
                self.phase.set(Phase::Reviewing);
                self.status_lbl.set_text("録音完了（確認中）");
                self.review_lbl.set_text(&format!(
                    "確認: {} サンプル / {} ms / ピーク {}",
                    sum.samples, sum.duration_ms, sum.peak_abs
                ));
            }
            Err(err) => {
                *self.captured.borrow_mut() = None;
                self.phase.set(Phase::Idle);
                self.status_lbl
                    .set_text(&format!("録音エラー: {}", err.message()));
                self.review_lbl.set_text("録音データなし");
            }
        }
        self.sync_buttons();
    }

    fn choose_output_path(&self) -> Option<PathBuf> {
        if let Some(path) = &self.fixed_output {
            return Some(path.clone());
        }
        let dialog = gtk::FileChooserNative::new(
            Some("録音 WAV を保存"),
            Some(&self.widget),
            gtk::FileChooserAction::Save,
            Some("保存"),
            Some("取消"),
        );
        dialog.set_current_name("recording.wav");
        let chosen = if dialog.run() == gtk::ResponseType::Accept {
            dialog.filename()
        } else {
            None
        };
        dialog.destroy();
        chosen
    }

    fn on_save(&self) {
        if self.phase.get() != Phase::Reviewing {
            return;
        }
        let wav_result = {
            let guard = self.captured.borrow();
            let Some(buf) = guard.as_ref() else {
                return;
            };
            encode_wav_pcm16_mono(&buf.pcm_bytes)
        };
        let wav = match wav_result {
            Ok(w) => w,
            Err(err) => {
                self.status_lbl
                    .set_text(&format!("保存失敗: {}", err.message()));
                return;
            }
        };
        let Some(target) = self.choose_output_path() else {
            self.status_lbl.set_text("保存を取消しました（確認中）");
            return;
        };
        match save_wav_exclusive(&target, &wav) {
            Ok(()) => {
                *self.captured.borrow_mut() = None;
                self.phase.set(Phase::Idle);
                self.status_lbl
                    .set_text(&format!("保存しました: {}", target.display()));
                self.review_lbl.set_text("録音データなし");
                self.sync_buttons();
            }
            Err(err) => {
                self.status_lbl
                    .set_text(&format!("保存拒否: {}", err.message()));
            }
        }
    }

    fn on_close(&self) {
        if let Some(mut w) = self.worker.borrow_mut().take() {
            w.control.request_cancel();
            if let Some(h) = w.handle.take() {
                let _ = h.join();
            }
        }
        self.widget.hide();
        gtk::main_quit();
    }
}
