#[cfg(target_os = "linux")]
mod linux {
    use gtk::{gio, glib, prelude::*};
    use sodashitsu_desktop_assistant::notices::{
        self, Action, DecisionRequest, DecisionState, OpenCheck, OpenRequest, Row, Update, View,
    };
    use sodashitsu_desktop_assistant::preferences::{Preferences, Store};
    use sodashitsu_management_client::loopback::{Loopback, validate_session};
    use sodashitsu_protocol::{
        notifications::{Status, live::Selection},
        pane_invocation::parse_id,
    };
    use std::{
        cell::{Cell, RefCell},
        collections::HashMap,
        ffi::OsStr,
        future::Future,
        process::ExitCode,
        rc::Rc,
    };
    use tokio::sync::{mpsc, oneshot, watch};
    use uuid::Uuid;

    mod conversation_window;
    mod live_portrait_window;
    mod materials_window;
    mod notice_detail_ui;
    mod portrait_window;
    mod recording_window;
    mod reminders_window;
    mod screenshot_window;
    mod settings_window;
    mod terminal_panel_window;

    const USAGE: &str = "Usage: soda-desktop-assistant notices [--url http://IP:PORT] --workspace UUID\n       soda-desktop-assistant terminal [--url http://IP:PORT] --workspace UUID --pane UUID --run UUID\n       soda-desktop-assistant conversation [--url http://IP:PORT] [--workspace UUID --pane UUID --run UUID]\n       soda-desktop-assistant reminders [--url http://IP:PORT] [--voice-profile ABS]\n       soda-desktop-assistant settings\n       soda-desktop-assistant screenshot\n       soda-desktop-assistant record [--output PATH]\n       soda-desktop-assistant materials [import <PATH> [--label NAME] | list | use <ID> | clear | remove <ID>]\n       soda-desktop-assistant os-speech [voices | speak --text TEXT [--voice NAME] [--rate N] [--volume N] [--out-wav PATH] [--timeout-ms MS]]\n       soda-desktop-assistant portrait [--live [--url http://IP:PORT]] [--character ID | --material ID] [--size N]\nUse SODA_SESSION from an authenticated local Sodashitsu session for notices, terminal, conversation, reminders and live portrait.";

    fn session() -> Result<String, &'static str> {
        let session = std::env::var("SODA_SESSION").map_err(|_| "SODA_SESSION is required")?;
        validate_session(&session).map_err(|_| "invalid SODA_SESSION")?;
        Ok(session)
    }

    fn endpoint(url: Option<&str>) -> Result<Loopback, &'static str> {
        if let Some(url) = url {
            return Loopback::parse(url)
                .map_err(|_| "expected a numeric HTTP loopback address with a port");
        }
        load_preferences()?
            .server_origin
            .ok_or("use --url or save the desktop connection address in settings")
    }

    fn load_preferences() -> Result<Preferences, &'static str> {
        let store = Store::for_current_user().map_err(|_| "could not locate desktop settings")?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| "could not read desktop settings")?;
        runtime
            .block_on(store.load())
            .map_err(|_| "could not read desktop settings")
            .map(Option::unwrap_or_default)
    }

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
                [a, workspace] if a == "--workspace" => (None, workspace),
                [a, url, b, workspace] if a == "--url" && b == "--workspace" => {
                    (Some(url.as_str()), workspace)
                }
                [a, workspace, b, url] if a == "--workspace" && b == "--url" => {
                    (Some(url.as_str()), workspace)
                }
                _ => return Err(USAGE),
            };
            if verb != "notices" {
                return Err(USAGE);
            }
            let workspace = parse_id(workspace).ok_or("invalid workspace UUID")?;
            Ok(Self {
                endpoint: endpoint(url)?,
                workspace,
                session: session()?,
            })
        }
    }

    struct Worker {
        stop: oneshot::Sender<()>,
        thread: std::thread::JoinHandle<()>,
    }

    impl Worker {
        fn start<F>(
            name: &str,
            operation: impl FnOnce(oneshot::Receiver<()>) -> F + Send + 'static,
        ) -> std::io::Result<Self>
        where
            F: Future<Output = ()>,
        {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            let (stop, cancelled) = oneshot::channel();
            let thread = std::thread::Builder::new()
                .name(name.to_owned())
                .spawn(move || runtime.block_on(operation(cancelled)))?;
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
        if args == ["settings"] {
            return settings_window::run();
        }
        if args == ["screenshot"] {
            return screenshot_window::run();
        }
        if let [verb, flags @ ..] = args.as_slice()
            && verb == "record"
        {
            return recording_window::run(flags);
        }
        if let [verb, flags @ ..] = args.as_slice()
            && verb == "materials"
        {
            return materials_window::run(flags);
        }
        if let [verb, flags @ ..] = args.as_slice()
            && verb == "os-speech"
        {
            return sodashitsu_desktop_assistant::os_speech::run_cli(flags);
        }
        if let [verb, flags @ ..] = args.as_slice()
            && verb == "reminders"
        {
            return reminders_window::run(flags);
        }
        if let [verb, flags @ ..] = args.as_slice()
            && verb == "portrait"
        {
            return portrait_window::run(flags);
        }
        if let [verb, flags @ ..] = args.as_slice()
            && verb == "terminal"
        {
            return terminal_panel_window::run(flags);
        }
        if let [verb, flags @ ..] = args.as_slice()
            && verb == "conversation"
        {
            return conversation_window::run(flags);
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
        let (actions, requests) = mpsc::channel(1);
        let (ext_cmd_tx, mut ext_cmd_rx) = mpsc::channel::<ExtNoticeCmd>(8);
        let (ext_evt_tx, ext_evt_rx) = mpsc::channel::<ExtNoticeEvt>(16);
        let endpoint = options.endpoint;
        let worker_session = options.session.clone();
        let worker = match Worker::start("soda-notices", move |cancelled| async move {
            let (notice_cancel_tx, notice_cancel_rx) = tokio::sync::oneshot::channel();
            let (ext_cancel_tx, mut ext_cancel_rx) = tokio::sync::oneshot::channel();
            tokio::spawn(async move {
                let _ = cancelled.await;
                let _ = notice_cancel_tx.send(());
                let _ = ext_cancel_tx.send(());
            });
            let notice_fut = notices::follow(
                options.endpoint,
                &options.session,
                options.workspace,
                updates,
                Some(requests),
                notice_cancel_rx,
            );
            let ext_fut = async move {
                loop {
                    tokio::select! {
                        _ = &mut ext_cancel_rx => break,
                        cmd = ext_cmd_rx.recv() => {
                            let Some(cmd) = cmd else { break; };
                            match cmd {
                                ExtNoticeCmd::List => {
                                    let res = sodashitsu_desktop_assistant::extension_notices::list_notices(endpoint, &worker_session).await;
                                    let _ = ext_evt_tx.send(ExtNoticeEvt::Listed(res)).await;
                                }
                                ExtNoticeCmd::Confirm(notice) => {
                                    let res = sodashitsu_desktop_assistant::extension_notices::confirm_open(endpoint, &worker_session, &notice).await;
                                    let _ = ext_evt_tx.send(ExtNoticeEvt::Confirmed(res)).await;
                                }
                            }
                        }
                    }
                }
            };
            tokio::join!(notice_fut, ext_fut);
        }) {
            Ok(worker) => worker,
            Err(_) => {
                eprintln!("could not start the desktop notice connection");
                return ExitCode::from(1);
            }
        };
        let _window = window(display, endpoint, actions, ext_cmd_tx, ext_evt_rx);
        gtk::main();
        if !worker.stop() {
            eprintln!("the desktop notice connection ended unexpectedly");
            return ExitCode::from(1);
        }
        ExitCode::SUCCESS
    }

    struct Launcher {
        endpoint: Loopback,
        actions: mpsc::Sender<Action>,
        updates: watch::Receiver<Update>,
        feedback: gtk::Label,
        pending: Cell<bool>,
        alive: Cell<bool>,
        latest_action: Cell<u64>,
        focus_rows: RefCell<HashMap<Uuid, glib::WeakRef<gtk::Button>>>,
        focus_heading: gtk::Label,
        headlines: RefCell<HashMap<Uuid, String>>,
        headline_labels: RefCell<HashMap<Uuid, glib::WeakRef<gtk::Label>>>,
        headline_epoch: Cell<u64>,
    }

    const STALE_NOTICE: &str = "この通知の待機は終了しました。";
    const CHANGED_NOTICE: &str = "通知の状態が変わりました。";
    const CHECK_FAILED: &str = "通知の状態を確認できませんでした。";
    const LAUNCH_FAILED: &str = "端末ウィンドウを起動できませんでした。";
    const CHILD_FAILED: &str = "端末ウィンドウが異常終了しました。";

    impl Launcher {
        fn decide(&self, selection: Selection, row: Row, epoch: u32, status: Status) -> bool {
            if self.pending.get() || !self.alive.get() {
                return false;
            }
            let update = self.updates.borrow();
            if !update.owns_decision(selection, row, status) || update.decision_epoch != epoch {
                self.feedback.set_label(CHANGED_NOTICE);
                return false;
            }
            if !can_decide(update.decision_state) {
                return false;
            }
            if self
                .actions
                .try_send(Action::Decide(DecisionRequest {
                    selection,
                    row,
                    status,
                    epoch,
                }))
                .is_err()
            {
                self.feedback.set_label(CHECK_FAILED);
                return false;
            }
            self.feedback.set_label("");
            true
        }

        fn open(self: &Rc<Self>, selection: Selection, row: Row) {
            if self.pending.get() || !self.alive.get() {
                return;
            }
            let action = self.latest_action.get().wrapping_add(1);
            self.latest_action.set(action);
            if !self.updates.borrow().owns(selection, row) {
                self.feedback.set_label(STALE_NOTICE);
                return;
            }
            let (reply, confirmed) = oneshot::channel();
            let request = OpenRequest {
                selection,
                row,
                reply,
            };
            if self.actions.try_send(Action::Open(request)).is_err() {
                self.feedback.set_label(CHECK_FAILED);
                return;
            }
            self.pending.set(true);
            self.feedback.set_label("通知の状態を確認中…");
            let launcher = Rc::clone(self);
            glib::MainContext::default().spawn_local(async move {
                let result = confirmed.await;
                launcher.pending.set(false);
                if !launcher.alive.get() {
                    return;
                }
                let feedback = match result {
                    Ok(OpenCheck::Current) => launcher.launch_current(selection, row, action),
                    Ok(OpenCheck::Stale) => STALE_NOTICE,
                    Ok(OpenCheck::Unavailable) | Err(_) => CHECK_FAILED,
                };
                launcher.feedback.set_label(feedback);
            });
        }

        fn launch_current(
            self: &Rc<Self>,
            selection: Selection,
            row: Row,
            action: u64,
        ) -> &'static str {
            if !self.updates.borrow().owns(selection, row) {
                return STALE_NOTICE;
            }
            self.launch_verified(selection, row, action)
        }

        // Only called following a freshly validated receipt for the exact tuple.
        fn launch_verified(
            self: &Rc<Self>,
            selection: Selection,
            row: Row,
            action: u64,
        ) -> &'static str {
            if !matches!(self.updates.borrow().view, View::Connected { .. }) {
                return CHECK_FAILED;
            }
            let Ok(executable) = std::env::current_exe() else {
                return LAUNCH_FAILED;
            };
            let url = format!("http://{}", self.endpoint.address());
            let workspace = selection.workspace_id.to_string();
            let pane = row.pane_id.to_string();
            let run = row.run_id.to_string();
            let argv = [
                executable.as_os_str(),
                OsStr::new("terminal"),
                OsStr::new("--url"),
                OsStr::new(&url),
                OsStr::new("--workspace"),
                OsStr::new(&workspace),
                OsStr::new("--pane"),
                OsStr::new(&pane),
                OsStr::new("--run"),
                OsStr::new(&run),
            ];
            let launcher = gio::SubprocessLauncher::new(
                gio::SubprocessFlags::STDOUT_SILENCE | gio::SubprocessFlags::STDERR_SILENCE,
            );
            let child = launcher.spawn(&argv);
            match child {
                Ok(child) => {
                    let owner = Rc::downgrade(self);
                    child.wait_check_async(gio::Cancellable::NONE, move |result| {
                        if result.is_err()
                            && let Some(owner) = owner.upgrade()
                            && owner.alive.get()
                            && owner.latest_action.get() == action
                        {
                            owner.feedback.set_label(CHILD_FAILED);
                        }
                    });
                    ""
                }
                Err(_) => LAUNCH_FAILED,
            }
        }
    }

    enum ExtNoticeCmd {
        List,
        Confirm(sodashitsu_desktop_assistant::extension_notices::ExtensionNotice),
    }

    enum ExtNoticeEvt {
        Listed(
            Result<
                Vec<sodashitsu_desktop_assistant::extension_notices::ExtensionNotice>,
                sodashitsu_desktop_assistant::extension_notices::NoticeError,
            >,
        ),
        Confirmed(
            Result<
                sodashitsu_desktop_assistant::extension_notices::ConfirmStatus,
                sodashitsu_desktop_assistant::extension_notices::NoticeError,
            >,
        ),
    }

    fn reap_ext_children(children: &mut Vec<std::process::Child>) {
        children.retain_mut(|child| !matches!(child.try_wait(), Ok(Some(_))));
    }

    fn terminate_ext_children(children: &mut Vec<std::process::Child>) {
        for child in children.iter_mut() {
            if matches!(child.try_wait(), Ok(None)) {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        children.clear();
    }

    fn spawn_ext_webview(endpoint: Loopback) -> Result<std::process::Child, String> {
        let exe = std::env::current_exe().map_err(|e| format!("バイナリー位置取得失敗: {e}"))?;
        let webview = exe
            .parent()
            .ok_or_else(|| "親ディレクトリーが見つかりません".to_owned())?
            .join("soda-desktop-webview");
        std::process::Command::new(&webview)
            .arg("--url")
            .arg(format!("http://{}", endpoint.address()))
            .env_remove("SODA_SESSION")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("専用窓の起動失敗: {e}"))
    }

    fn window(
        mut updates: watch::Receiver<Update>,
        endpoint: Loopback,
        actions: mpsc::Sender<Action>,
        ext_cmd_tx: mpsc::Sender<ExtNoticeCmd>,
        mut ext_evt_rx: mpsc::Receiver<ExtNoticeEvt>,
    ) -> gtk::Window {
        let window = gtk::Window::builder()
            .title("操舵室の待機通知")
            .default_width(380)
            .default_height(300)
            .build();

        let layout = gtk::Box::new(gtk::Orientation::Vertical, 12);
        layout.set_border_width(16);
        let status = gtk::Label::new(None);
        status.set_xalign(0.0);
        status.set_selectable(true);
        status.set_can_focus(true);
        layout.pack_start(&status, false, false, 0);
        let decision_status = gtk::Label::new(None);
        decision_status.set_xalign(0.0);
        decision_status.set_line_wrap(true);
        decision_status.set_no_show_all(true);
        layout.pack_start(&decision_status, false, false, 0);

        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::None);
        let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.add(&list);
        layout.pack_start(&scroll, true, true, 0);

        let feedback = gtk::Label::new(None);
        feedback.set_xalign(0.0);
        feedback.set_line_wrap(true);
        layout.pack_start(&feedback, false, false, 0);
        let launcher = Rc::new(Launcher {
            endpoint,
            actions,
            updates: updates.clone(),
            feedback,
            pending: Cell::new(false),
            alive: Cell::new(true),
            latest_action: Cell::new(0),
            focus_rows: RefCell::new(HashMap::new()),
            focus_heading: status.clone(),
            headlines: RefCell::new(HashMap::new()),
            headline_labels: RefCell::new(HashMap::new()),
            headline_epoch: Cell::new(0),
        });

        let close = gtk::Button::with_label("閉じる");
        close.set_halign(gtk::Align::End);
        let reference = window.downgrade();
        close.connect_clicked(move |_| {
            if let Some(window) = reference.upgrade() {
                window.close();
            }
        });
        layout.pack_end(&close, false, false, 0);
        // Extension notifications panel (T7.14.notification)
        let ext_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let ext_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let ext_refresh = gtk::Button::with_label("拡張通知を更新");
        if let Some(acc) = ext_refresh.accessible() {
            acc.set_name("拡張通知を更新");
        }
        let ext_combo = gtk::ComboBoxText::new();
        if let Some(acc) = ext_combo.accessible() {
            acc.set_name("拡張通知");
        }
        let ext_open = gtk::Button::with_label("拡張へ進む");
        ext_open.set_sensitive(false);
        if let Some(acc) = ext_open.accessible() {
            acc.set_name("拡張へ進む");
        }
        ext_row.pack_start(&ext_refresh, false, false, 0);
        ext_row.pack_start(&ext_combo, true, true, 0);
        ext_row.pack_end(&ext_open, false, false, 0);
        ext_box.pack_start(&ext_row, false, false, 0);

        let ext_result = gtk::Label::new(Some("拡張通知: 未取得"));
        ext_result.set_xalign(0.0);
        ext_result.set_line_wrap(true);
        ext_result.set_selectable(true);
        if let Some(acc) = ext_result.accessible() {
            acc.set_name("拡張通知結果");
        }
        ext_box.pack_start(&ext_result, false, false, 0);
        layout.pack_start(&ext_box, false, false, 0);

        let ext_items: Rc<
            RefCell<Vec<sodashitsu_desktop_assistant::extension_notices::ExtensionNotice>>,
        > = Rc::new(RefCell::new(Vec::new()));
        let ext_children: Rc<RefCell<Vec<std::process::Child>>> = Rc::new(RefCell::new(Vec::new()));

        {
            let tx = ext_cmd_tx.clone();
            let res_label = ext_result.clone();
            ext_refresh.connect_clicked(move |_| {
                res_label.set_label("拡張通知を取得中...");
                let _ = tx.try_send(ExtNoticeCmd::List);
            });
        }
        {
            let tx = ext_cmd_tx.clone();
            let items_ref = Rc::clone(&ext_items);
            let combo_ref = ext_combo.clone();
            let res_label = ext_result.clone();
            ext_open.connect_clicked(move |_| {
                let Some(idx) = combo_ref.active() else {
                    res_label.set_label("拡張通知が選択されていません");
                    return;
                };
                let items = items_ref.borrow();
                let Some(item) = items.get(idx as usize).cloned() else {
                    res_label.set_label("拡張通知が見つかりません");
                    return;
                };
                res_label.set_label("拡張通知を確認中...");
                let _ = tx.try_send(ExtNoticeCmd::Confirm(item));
            });
        }

        window.add(&layout);

        let initial = updates.borrow_and_update().clone();
        render(&status, &decision_status, &list, &initial, &launcher);
        initial.rendered();
        window.show_all();

        notice_detail_ui::follow_headlines(Rc::clone(&launcher));
        let render_launcher = Rc::clone(&launcher);
        let watcher = glib::MainContext::default().spawn_local(async move {
            while updates.changed().await.is_ok() {
                let update = updates.borrow_and_update().clone();
                render(&status, &decision_status, &list, &update, &render_launcher);
                update.rendered();
            }
        });
        let ext_watcher = {
            let items_ref = Rc::clone(&ext_items);
            let combo_ref = ext_combo.clone();
            let open_ref = ext_open.clone();
            let res_label = ext_result.clone();
            let children_ref = Rc::clone(&ext_children);
            glib::MainContext::default().spawn_local(async move {
                while let Some(evt) = ext_evt_rx.recv().await {
                    match evt {
                        ExtNoticeEvt::Listed(Ok(items)) => {
                            combo_ref.remove_all();
                            for item in &items {
                                combo_ref.append_text(&item.display_label());
                            }
                            let has = !items.is_empty();
                            if has {
                                combo_ref.set_active(Some(0));
                                res_label.set_label(&format!("拡張通知: {} 件取得", items.len()));
                            } else {
                                res_label.set_label("拡張通知はありません");
                            }
                            open_ref.set_sensitive(has);
                            *items_ref.borrow_mut() = items;
                        }
                        ExtNoticeEvt::Listed(Err(err)) => {
                            combo_ref.remove_all();
                            items_ref.borrow_mut().clear();
                            open_ref.set_sensitive(false);
                            res_label.set_label(&err.to_string());
                        }
                        ExtNoticeEvt::Confirmed(Ok(
                            sodashitsu_desktop_assistant::extension_notices::ConfirmStatus::Current,
                        )) => {
                            let mut list = children_ref.borrow_mut();
                            reap_ext_children(&mut list);
                            match spawn_ext_webview(endpoint) {
                                Ok(child) => {
                                    list.push(child);
                                    res_label.set_label("拡張専用窓を開きました");
                                }
                                Err(msg) => res_label.set_label(&msg),
                            }
                        }
                        ExtNoticeEvt::Confirmed(Ok(
                            sodashitsu_desktop_assistant::extension_notices::ConfirmStatus::Stale,
                        )) => {
                            res_label.set_label("この拡張通知は失効しました");
                        }
                        ExtNoticeEvt::Confirmed(Err(err)) => {
                            res_label.set_label(&err.to_string());
                        }
                    }
                }
            })
        };
        let ext_children_cleanup = Rc::clone(&ext_children);
        window.connect_destroy(move |_| {
            launcher.alive.set(false);
            watcher.abort();
            ext_watcher.abort();
            terminate_ext_children(&mut ext_children_cleanup.borrow_mut());
            gtk::main_quit();
        });
        window
    }

    fn can_decide(state: DecisionState) -> bool {
        matches!(state, DecisionState::Ready | DecisionState::Failed)
    }

    fn render(
        status: &gtk::Label,
        decision_status: &gtk::Label,
        list: &gtk::ListBox,
        update: &Update,
        launcher: &Rc<Launcher>,
    ) {
        launcher.focus_rows.borrow_mut().clear();
        launcher.headline_labels.borrow_mut().clear();
        if launcher.headline_epoch.get() != update.source_epoch
            || !matches!(update.view, View::Connected { .. })
        {
            launcher.headlines.borrow_mut().clear();
            launcher.headline_epoch.set(update.source_epoch);
        }
        for child in list.children() {
            list.remove(&child);
        }
        let message = match update.decision_state {
            DecisionState::Ready => "",
            DecisionState::Saving => "通知の判断を保存中…",
            DecisionState::Failed => "通知の判断を保存できませんでした。",
            DecisionState::Unconfirmed => "判断の保存結果を確認しています。",
            DecisionState::Blocked => {
                "判断の保存結果が不明です。追加の判断には通知ウィンドウを開き直してください。"
            }
        };
        decision_status.set_label(message);
        decision_status.set_visible(!message.is_empty());
        status.set_label(&match &update.view {
            View::Connecting => "接続中".to_owned(),
            View::Disconnected => "接続が切断されました".to_owned(),
            View::AuthorizationRequired => "認証が必要です".to_owned(),
            View::Connected { waiting, deferred } => {
                add_rows(list, waiting, update, false, launcher);
                let heading = gtk::Label::new(Some(&format!("先送り {}件", deferred.len())));
                heading.set_xalign(0.0);
                heading.set_margin_top(12);
                list.add(&heading);
                add_rows(list, deferred, update, true, launcher);
                let heading = if waiting
                    .iter()
                    .any(|row| row.kind == sodashitsu_protocol::notifications::Kind::Completed)
                {
                    "通知"
                } else {
                    "入力待ち"
                };
                format!("{heading} {}件", waiting.len())
            }
        });
        list.show_all();
    }

    fn add_rows(
        list: &gtk::ListBox,
        rows: &[Row],
        update: &Update,
        deferred: bool,
        launcher: &Rc<Launcher>,
    ) {
        for row in rows {
            let pane = row.pane_id.as_hyphenated().to_string();
            let run = row.run_id.as_hyphenated().to_string();
            let kind = match row.kind {
                sodashitsu_protocol::notifications::Kind::Waiting => "",
                sodashitsu_protocol::notifications::Kind::Completed => "完了  ",
            };
            let label = gtk::Label::new(Some(&format!(
                "{kind}ペイン {}  実行 {}",
                &pane[..8],
                &run[..8]
            )));
            label.set_xalign(0.0);
            if !deferred {
                if let Some(headline) = launcher.headlines.borrow().get(&row.notice_id) {
                    label.set_label(&format!("{} — {}", label.text(), headline));
                }
                launcher
                    .headline_labels
                    .borrow_mut()
                    .insert(row.notice_id, label.downgrade());
            }
            let item = gtk::Box::new(gtk::Orientation::Vertical, 4);
            item.set_margin_top(6);
            item.set_margin_bottom(6);
            item.pack_start(&label, true, true, 0);
            if let Some(selection) = update.selection {
                let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                let open = gtk::Button::with_label("端末を開く");
                if let Some(accessible) = open.accessible() {
                    accessible.set_name(&format!("端末を開く {} {}", &pane[..8], &run[..8]));
                }
                open.set_sensitive(!matches!(
                    update.decision_state,
                    DecisionState::Saving | DecisionState::Unconfirmed
                ));
                let opening = Rc::clone(launcher);
                let row = *row;
                open.connect_clicked(move |_| opening.open(selection, row));
                buttons.pack_start(&open, false, false, 0);
                if !deferred {
                    let detail = gtk::Button::with_label("作業要約・返信");
                    if let Some(accessible) = detail.accessible() {
                        accessible.set_name(&format!(
                            "作業要約・返信 {} {}",
                            &pane[..8],
                            &run[..8]
                        ));
                    }
                    launcher
                        .focus_rows
                        .borrow_mut()
                        .insert(row.notice_id, detail.downgrade());
                    let owner = Rc::clone(launcher);
                    detail.connect_clicked(move |button| {
                        if let Some(parent) = button.toplevel().and_downcast::<gtk::Window>() {
                            notice_detail_ui::open(
                                &parent,
                                button,
                                selection,
                                row,
                                Rc::clone(&owner),
                            );
                        }
                    });
                    buttons.pack_start(&detail, false, false, 0);
                }
                let epoch = update.decision_epoch;
                let decisions = [(Status::Deferred, "先送り"), (Status::Resolved, "対応済み")];
                for (decision, label) in decisions
                    .into_iter()
                    .filter(|(decision, _)| !deferred || *decision == Status::Resolved)
                {
                    let button = gtk::Button::with_label(label);
                    if let Some(accessible) = button.accessible() {
                        accessible.set_name(&format!("{label} {} {}", &pane[..8], &run[..8]));
                    }
                    button.set_sensitive(can_decide(update.decision_state));
                    let chooser = Rc::clone(launcher);
                    button.connect_clicked(move |button| {
                        if chooser.decide(selection, row, epoch, decision) {
                            button.set_sensitive(false);
                        }
                    });
                    buttons.pack_start(&button, false, false, 0);
                }
                item.pack_start(&buttons, false, false, 0);
            }
            list.add(&item);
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
