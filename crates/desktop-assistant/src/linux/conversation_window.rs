use super::{USAGE, Worker, endpoint, session};
use gtk::{glib, prelude::*};
use sodashitsu_desktop_assistant::{
    conversation::{self, Role, Target, View},
    extension_actions::{self, ExtensionOperation},
};
use sodashitsu_management_client::loopback::Loopback;
use sodashitsu_protocol::pane_invocation::parse_id;
use std::process::ExitCode;
use std::process::{Child, Command, Stdio};
use tokio::sync::{mpsc, watch};

struct Options {
    endpoint: Loopback,
    target: Option<Target>,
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
        let id = |value: Option<&str>| {
            parse_id(value.ok_or(USAGE)?).ok_or("expected canonical non-nil target UUIDs")
        };
        let target = match (workspace, pane, run) {
            (None, None, None) => None,
            (Some(workspace), Some(pane), Some(run)) => Some(Target {
                workspace_id: id(Some(workspace))?,
                pane_id: id(Some(pane))?,
                run_id: id(Some(run))?,
            }),
            _ => return Err(USAGE),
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
    let Some(target) = options.target else {
        return dedicated(options.endpoint, session);
    };
    let (updates, display) = watch::channel(View::Connecting);
    let (refresh, reload) = mpsc::channel(1);
    let (ext_cmd_tx, mut ext_cmd_rx) = mpsc::channel::<ExtCommand>(8);
    let (ext_evt_tx, ext_evt_rx) = mpsc::channel::<ExtEvent>(16);
    let worker_endpoint = options.endpoint;
    let worker_session = session.clone();
    let start = Worker::start("soda-conversation", move |cancelled| async move {
        let (conv_cancel_tx, conv_cancel_rx) = tokio::sync::oneshot::channel();
        let (ext_cancel_tx, mut ext_cancel_rx) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let _ = cancelled.await;
            let _ = conv_cancel_tx.send(());
            let _ = ext_cancel_tx.send(());
        });
        let conv_fut = conversation::follow(
            worker_endpoint,
            &worker_session,
            target,
            updates,
            reload,
            conv_cancel_rx,
        );
        let ext_session = worker_session.clone();
        let ext_fut = async move {
            loop {
                tokio::select! {
                    _ = &mut ext_cancel_rx => break,
                    cmd = ext_cmd_rx.recv() => {
                        let Some(cmd) = cmd else { break; };
                        match cmd {
                            ExtCommand::List => {
                                let res = extension_actions::list_for_target(worker_endpoint, &ext_session, target).await;
                                let _ = ext_evt_tx.send(ExtEvent::Listed(res)).await;
                            }
                            ExtCommand::Invoke { op, params_text } => {
                                let res = extension_actions::invoke_for_target(worker_endpoint, &ext_session, target, &op, &params_text).await;
                                let _ = ext_evt_tx.send(ExtEvent::Invoked(res)).await;
                            }
                        }
                    }
                }
            }
        };
        tokio::join!(conv_fut, ext_fut);
    });
    let Ok(worker) = start else {
        eprintln!("could not start the desktop conversation connection");
        return ExitCode::from(1);
    };
    let _window = window(options.endpoint, display, refresh, ext_cmd_tx, ext_evt_rx);
    gtk::main();
    if !worker.stop() {
        eprintln!("the desktop conversation connection ended unexpectedly");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

enum ExtCommand {
    List,
    Invoke {
        op: ExtensionOperation,
        params_text: String,
    },
}

enum ExtEvent {
    Listed(Result<Vec<ExtensionOperation>, extension_actions::ActionError>),
    Invoked(Result<extension_actions::OperationOutcome, extension_actions::ActionError>),
}

fn reap_finished_children(children: &mut Vec<Child>) {
    children.retain_mut(|child| !matches!(child.try_wait(), Ok(Some(_))));
}

fn terminate_children(children: &mut Vec<Child>) {
    for child in children.iter_mut() {
        if matches!(child.try_wait(), Ok(None)) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    children.clear();
}

fn spawn_extension_webview(endpoint: Loopback) -> Result<Child, String> {
    let exe = std::env::current_exe().map_err(|e| format!("バイナリー位置取得失敗: {e}"))?;
    let webview = exe
        .parent()
        .ok_or_else(|| "親ディレクトリーが見つかりません".to_owned())?
        .join("soda-desktop-webview");
    Command::new(&webview)
        .arg("--url")
        .arg(format!("http://{}", endpoint.address()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("専用窓の起動失敗 ({}): {e}", webview.display()))
}

fn window(
    endpoint: Loopback,
    mut updates: watch::Receiver<View>,
    refresh_requests: mpsc::Sender<()>,
    ext_cmd_tx: mpsc::Sender<ExtCommand>,
    mut ext_evt_rx: mpsc::Receiver<ExtEvent>,
) -> gtk::Window {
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

    // Extension dedicated actions bound to the conversation target.
    let ext_frame = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let ext_row1 = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let ext_refresh = gtk::Button::with_label("拡張操作を更新");
    if let Some(acc) = ext_refresh.accessible() {
        acc.set_name("拡張操作を更新");
    }
    let ext_combo = gtk::ComboBoxText::new();
    if let Some(acc) = ext_combo.accessible() {
        acc.set_name("拡張操作");
    }
    let ext_open_window = gtk::Button::with_label("拡張専用窓を開く");
    if let Some(acc) = ext_open_window.accessible() {
        acc.set_name("拡張専用窓を開く");
    }
    ext_row1.pack_start(&ext_refresh, false, false, 0);
    ext_row1.pack_start(&ext_combo, true, true, 0);
    ext_row1.pack_end(&ext_open_window, false, false, 0);
    ext_frame.pack_start(&ext_row1, false, false, 0);

    let ext_row2 = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let ext_params = gtk::Entry::new();
    ext_params.set_text("{}");
    if let Some(acc) = ext_params.accessible() {
        acc.set_name("拡張操作引数");
    }
    let ext_run = gtk::Button::with_label("拡張操作を実行");
    ext_run.set_sensitive(false);
    if let Some(acc) = ext_run.accessible() {
        acc.set_name("拡張操作を実行");
    }
    ext_row2.pack_start(&ext_params, true, true, 0);
    ext_row2.pack_end(&ext_run, false, false, 0);
    ext_frame.pack_start(&ext_row2, false, false, 0);

    let ext_result = gtk::Label::new(Some("拡張操作: 未取得"));
    ext_result.set_xalign(0.0);
    ext_result.set_line_wrap(true);
    ext_result.set_selectable(true);
    if let Some(acc) = ext_result.accessible() {
        acc.set_name("拡張操作結果");
    }
    ext_frame.pack_start(&ext_result, false, false, 0);
    layout.pack_start(&ext_frame, false, false, 0);

    let ext_ops: Rc<RefCell<Vec<ExtensionOperation>>> = Rc::new(RefCell::new(Vec::new()));
    let webview_children: Rc<RefCell<Vec<Child>>> = Rc::new(RefCell::new(Vec::new()));

    {
        let tx = ext_cmd_tx.clone();
        let res_label = ext_result.clone();
        ext_refresh.connect_clicked(move |_| {
            res_label.set_label("拡張操作を取得中...");
            let _ = tx.try_send(ExtCommand::List);
        });
    }
    {
        let tx = ext_cmd_tx.clone();
        let ops_ref = Rc::clone(&ext_ops);
        let combo_ref = ext_combo.clone();
        let params_ref = ext_params.clone();
        let res_label = ext_result.clone();
        ext_run.connect_clicked(move |_| {
            let Some(idx) = combo_ref.active() else {
                res_label.set_label("拡張操作が選択されていません");
                return;
            };
            let ops = ops_ref.borrow();
            let Some(op) = ops.get(idx as usize).cloned() else {
                res_label.set_label("拡張操作が見つかりません");
                return;
            };
            let params_text = params_ref.text().to_string();
            res_label.set_label("拡張操作を実行中...");
            let _ = tx.try_send(ExtCommand::Invoke { op, params_text });
        });
    }
    {
        let children_ref = Rc::clone(&webview_children);
        let res_label = ext_result.clone();
        ext_open_window.connect_clicked(move |_| {
            let mut list = children_ref.borrow_mut();
            reap_finished_children(&mut list);
            match spawn_extension_webview(endpoint) {
                Ok(child) => {
                    list.push(child);
                    res_label.set_label("拡張専用窓を開きました");
                }
                Err(msg) => {
                    res_label.set_label(&msg);
                }
            }
        });
    }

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
    let ext_watcher = {
        let ops_ref = Rc::clone(&ext_ops);
        let combo_ref = ext_combo.clone();
        let run_ref = ext_run.clone();
        let res_label = ext_result.clone();
        glib::MainContext::default().spawn_local(async move {
            while let Some(evt) = ext_evt_rx.recv().await {
                match evt {
                    ExtEvent::Listed(Ok(ops)) => {
                        combo_ref.remove_all();
                        for op in &ops {
                            combo_ref.append_text(&op.display_label());
                        }
                        let has_ops = !ops.is_empty();
                        if has_ops {
                            combo_ref.set_active(Some(0));
                            res_label.set_label(&format!("拡張操作: {} 件取得", ops.len()));
                        } else {
                            res_label.set_label("拡張操作: 対象に利用可能な操作はありません");
                        }
                        run_ref.set_sensitive(has_ops);
                        *ops_ref.borrow_mut() = ops;
                    }
                    ExtEvent::Listed(Err(err)) => {
                        combo_ref.remove_all();
                        ops_ref.borrow_mut().clear();
                        run_ref.set_sensitive(false);
                        res_label.set_label(&err.to_string());
                    }
                    ExtEvent::Invoked(Ok(outcome)) => {
                        res_label.set_label(&outcome.summary_line());
                    }
                    ExtEvent::Invoked(Err(err)) => {
                        res_label.set_label(&err.to_string());
                    }
                }
            }
        })
    };
    let children_cleanup = Rc::clone(&webview_children);
    window.connect_destroy(move |_| {
        watcher.abort();
        ext_watcher.abort();
        terminate_children(&mut children_cleanup.borrow_mut());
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

use sodashitsu_desktop_assistant::{
    conversation::actions as dedicated_actions, preferences::Store,
};
use sodashitsu_protocol::desktop_conversation::{Engine, Outcome, State};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

fn dedicated(endpoint: Loopback, session: String) -> ExitCode {
    let store = match Store::for_current_user() {
        Ok(store) => store,
        Err(_) => {
            eprintln!("could not locate desktop settings");
            return ExitCode::from(1);
        }
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(_) => return ExitCode::from(1),
    };
    let device = match runtime.block_on(store.device_id()) {
        Ok(id) => id,
        Err(_) => {
            eprintln!("could not read desktop identity");
            return ExitCode::from(1);
        }
    };
    let (updates, display) = watch::channel(dedicated_actions::Update::default());
    let (commands, requests) = mpsc::channel(8);
    let worker = match Worker::start("soda-desktop-actions", move |stop| async move {
        dedicated_actions::follow(endpoint, &session, device, updates, requests, stop).await;
    }) {
        Ok(worker) => worker,
        Err(_) => return ExitCode::from(1),
    };
    let _window = dedicated_window(display, commands);
    gtk::main();
    if !worker.stop() {
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

fn dedicated_window(
    mut updates: watch::Receiver<dedicated_actions::Update>,
    commands: mpsc::Sender<dedicated_actions::Command>,
) -> gtk::Window {
    use dedicated_actions::{Command, Connection, Progress, Rejection};
    let window = gtk::Window::builder()
        .title("操舵室の会話")
        .default_width(680)
        .default_height(600)
        .build();
    let layout = gtk::Box::new(gtk::Orientation::Vertical, 8);
    layout.set_border_width(16);
    window.add(&layout);
    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    if let Some(a) = status.accessible() {
        a.set_name("接続と対象の状態");
    }
    layout.pack_start(&status, false, false, 0);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let engine = gtk::ComboBoxText::new();
    engine.append(Some("claude"), "Claude Code");
    engine.append(Some("codex"), "Codex");
    engine.set_active(Some(0));
    if let Some(a) = engine.accessible() {
        a.set_name("エージェントの種類");
    }
    let start = gtk::Button::with_label("開始");
    let stop = gtk::Button::with_label("停止");
    row.pack_start(&engine, false, false, 0);
    row.pack_start(&start, false, false, 0);
    row.pack_start(&stop, false, false, 0);
    layout.pack_start(&row, false, false, 0);
    let conversation_status = gtk::Label::new(None);
    conversation_status.set_xalign(0.0);
    layout.pack_start(&conversation_status, false, false, 0);
    let text = gtk::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .wrap_mode(gtk::WrapMode::WordChar)
        .build();
    if let Some(a) = text.accessible() {
        a.set_name("会話本文");
    }
    let transcript = text.buffer().expect("GTK supplies a text buffer");
    let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.add(&text);
    layout.pack_start(&scroll, true, true, 0);
    let edit = gtk::Button::with_label("本文を編集");
    layout.pack_start(&edit, false, false, 0);
    let editor = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .build();
    if let Some(a) = editor.accessible() {
        a.set_name("送信本文");
    }
    let draft_buffer = editor.buffer().expect("GTK supplies a text buffer");
    let draft_scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    draft_scroll.set_size_request(-1, 100);
    draft_scroll.add(&editor);
    layout.pack_start(&draft_scroll, false, false, 0);
    let edit_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let cancel = gtk::Button::with_label("編集を取り消す");
    let send = gtk::Button::with_label("送信");
    edit_row.pack_start(&cancel, false, false, 0);
    edit_row.pack_start(&send, false, false, 0);
    layout.pack_start(&edit_row, false, false, 0);
    let feedback = gtk::Label::new(None);
    feedback.set_xalign(0.0);
    layout.pack_start(&feedback, false, false, 0);
    let bottom = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let refresh = gtk::Button::with_label("更新");
    let release = gtk::Button::with_label("結果不明のまま戻る");
    let close = gtk::Button::with_label("閉じる");
    bottom.pack_start(&refresh, false, false, 0);
    bottom.pack_start(&release, false, false, 0);
    bottom.pack_end(&close, false, false, 0);
    layout.pack_start(&bottom, false, false, 0);
    let editing = Rc::new(Cell::new(false));
    let version = Rc::new(Cell::new(0u64));
    let focus_intent = Rc::new(RefCell::new(None::<FocusIntent>));
    let rendering = Rc::new(Cell::new(false));
    let draft_target = Rc::new(RefCell::new(
        None::<(
            uuid::Uuid,
            Option<uuid::Uuid>,
            Option<uuid::Uuid>,
            Option<uuid::Uuid>,
        )>,
    ));
    {
        let version = version.clone();
        draft_buffer.connect_changed(move |_| version.set(version.get().wrapping_add(1)));
    }
    {
        let u = updates.clone();
        let c = commands.clone();
        let engine = engine.clone();
        let intent = focus_intent.clone();
        start.connect_clicked(move |_| {
            *intent.borrow_mut() = None;
            if let Some(stamp) = u.borrow().stamp.clone() {
                let selected = if engine.active_id().as_deref() == Some("codex") {
                    Engine::Codex
                } else {
                    Engine::Claude
                };
                let _ = c.try_send(Command::Start {
                    stamp,
                    engine: selected,
                });
            }
        });
    }
    {
        let u = updates.clone();
        let c = commands.clone();
        let parent = window.clone();
        let intent = focus_intent.clone();
        stop.connect_clicked(move |origin| {
            *intent.borrow_mut() = None;
            let Some(stamp) = u.borrow().stamp.clone() else {
                return;
            };
            let current = u.borrow().current.clone();
            let Some(binding) = current.and_then(|v| v.binding) else {
                return;
            };
            let d = gtk::Dialog::builder()
                .title("エージェントを停止")
                .transient_for(&parent)
                .modal(true)
                .destroy_with_parent(true)
                .build();
            let label = gtk::Label::new(Some(&format!(
                "{} の実行 {} を停止しますか？",
                engine_label(binding.engine),
                &binding.run_id.to_string()[..8]
            )));
            d.content_area().pack_start(&label, false, false, 12);
            d.add_button("キャンセル", gtk::ResponseType::Cancel);
            d.add_button("停止", gtk::ResponseType::Accept);
            d.set_default_response(gtk::ResponseType::Cancel);
            let c = c.clone();
            let origin = origin.clone();
            d.connect_response(move |dialog, response| {
                if response == gtk::ResponseType::Accept {
                    let _ = c.try_send(Command::Stop {
                        stamp: stamp.clone(),
                    });
                }
                dialog.close();
                origin.grab_focus();
            });
            d.show_all();
        });
    }
    {
        let u = updates.clone();
        let editing = editing.clone();
        let target = draft_target.clone();
        let editor = editor.clone();
        let draft_scroll = draft_scroll.clone();
        let edit_row = edit_row.clone();
        let send = send.clone();
        let cancel = cancel.clone();
        let intent = focus_intent.clone();
        edit.connect_clicked(move |button| {
            *intent.borrow_mut() = None;
            if let Some(stamp) = u.borrow().stamp.as_ref() {
                *target.borrow_mut() = Some((stamp.boot, stamp.revision, stamp.run, stamp.actor));
                editing.set(true);
                draft_scroll.show();
                edit_row.show();
                send.set_sensitive(true);
                cancel.set_sensitive(true);
                button.set_sensitive(false);
                editor.grab_focus();
            }
        });
    }
    {
        let editing = editing.clone();
        let target = draft_target.clone();
        let buffer = draft_buffer.clone();
        let edit = edit.clone();
        let draft_scroll = draft_scroll.clone();
        let edit_row = edit_row.clone();
        let intent = focus_intent.clone();
        cancel.connect_clicked(move |_| {
            *intent.borrow_mut() = None;
            editing.set(false);
            *target.borrow_mut() = None;
            buffer.set_text("");
            draft_scroll.hide();
            edit_row.hide();
            edit.set_sensitive(true);
            edit.grab_focus();
        });
    }
    {
        let u = updates.clone();
        let c = commands.clone();
        let buffer = draft_buffer.clone();
        let version = version.clone();
        let editing = editing.clone();
        let intent = focus_intent.clone();
        let parent = window.downgrade();
        let editor = editor.clone();
        let rendering = rendering.clone();
        send.connect_clicked(move |button| {
            if !button.is_mapped() || !button.is_sensitive() || !editing.get() {
                return;
            }
            let Some(stamp) = u.borrow().stamp.clone() else {
                return;
            };
            let text = buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), true)
                .map(|s| s.to_string())
                .unwrap_or_default();
            let draft = version.get();
            let owns_focus = parent.upgrade().is_some_and(|w| {
                w.is_active()
                    && w.focused_widget().is_some_and(|focused| {
                        focused == editor.clone().upcast::<gtk::Widget>()
                            || focused == button.clone().upcast::<gtk::Widget>()
                    })
            });
            *intent.borrow_mut() = None;
            if c.try_send(Command::Send {
                stamp: stamp.clone(),
                text,
                draft,
            })
            .is_ok()
            {
                if owns_focus {
                    *intent.borrow_mut() = Some(FocusIntent {
                        stamp,
                        draft,
                        version: draft,
                        sent: false,
                    });
                }
                rendering.set(true);
                button.set_sensitive(false);
                rendering.set(false);
            }
        });
    }
    {
        let send = send.clone();
        editor.connect_key_press_event(move |_, event| {
            if event.keyval() == gtk::gdk::keys::constants::Return
                && event.state().contains(gtk::gdk::ModifierType::CONTROL_MASK)
            {
                send.clicked();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
    }
    {
        let c = commands.clone();
        refresh.connect_clicked(move |_| {
            let _ = c.try_send(Command::Refresh);
        });
    }
    {
        let u = updates.clone();
        let c = commands.clone();
        release.connect_clicked(move |_| {
            let update = u.borrow();
            if let (Some(stamp), Some(operation)) = (update.stamp.clone(), update.operation) {
                let _ = c.try_send(Command::Release { stamp, operation });
            }
        });
    }
    {
        let w = window.downgrade();
        close.connect_clicked(move |_| {
            if let Some(w) = w.upgrade() {
                w.close();
            }
        });
    }
    window.connect_key_press_event(|window, event| {
        if event.keyval() == gtk::gdk::keys::constants::Escape {
            window.close();
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    window.show_all();
    {
        let intent = focus_intent.clone();
        let rendering = rendering.clone();
        window.connect_set_focus(move |_, _| {
            if !rendering.get() {
                *intent.borrow_mut() = None;
            }
        });
    }
    {
        let intent = focus_intent.clone();
        window.connect_is_active_notify(move |w| {
            if !w.is_active() {
                *intent.borrow_mut() = None;
            }
        });
    }
    let parent = window.downgrade();
    let watcher = glib::MainContext::default().spawn_local(async move {
        let mut previous_view = None;
        loop {
            let update = updates.borrow_and_update().clone();
            rendering.set(true);
            let connected = update.connection == Connection::Connected;
            let current = update.current.as_ref();
            let stamp = update.stamp.as_ref();
            let same_target = match (draft_target.borrow().as_ref(), stamp) {
                (Some(old), Some(s)) => *old == (s.boot, s.revision, s.run, s.actor),
                _ => false,
            };
            if update.connection == Connection::AuthorizationRequired
                || (connected
                    && draft_target.borrow().is_some()
                    && !same_target
                    && stamp.is_some_and(|s| {
                        s.actor.is_some()
                            || current.is_some_and(|c| {
                                matches!(
                                    c.state,
                                    State::Changed | State::Stopped | State::Uncreated
                                )
                            })
                    }))
            {
                editing.set(false);
                *draft_target.borrow_mut() = None;
                draft_buffer.set_text("");
            }
            if !connected {
                editing.set(false);
            }
            let clear_draft = should_clear_draft(
                &update.progress,
                stamp,
                draft_target.borrow().as_ref(),
                version.get(),
            );
            if clear_draft {
                editing.set(false);
                draft_buffer.set_text("");
                *draft_target.borrow_mut() = None;
            }
            let busy = matches!(update.progress, Progress::Pending | Progress::Unknown);
            let ready = current.is_some_and(|c| {
                c.state == State::Ready && c.binding.as_ref().is_some_and(|b| b.agent_id.is_some())
            });
            let startable = current.is_some_and(|c| {
                matches!(c.state, State::Uncreated | State::Stopped)
                    && !c.engines.is_empty()
                    && c.operation_id.is_some()
            });
            if let Some(c) = current {
                let chosen = if engine.active_id().as_deref() == Some("codex") {
                    Engine::Codex
                } else {
                    Engine::Claude
                };
                if !c.engines.contains(&chosen) {
                    if c.engines.contains(&Engine::Claude) {
                        engine.set_active_id(Some("claude"));
                    } else if c.engines.contains(&Engine::Codex) {
                        engine.set_active_id(Some("codex"));
                    }
                }
            }
            let stoppable = current.is_some_and(|c| {
                matches!(c.state, State::Ready | State::Unavailable)
                    && c.binding.as_ref().is_some_and(|b| b.agent_id.is_some())
                    && c.operation_id.is_some()
            });
            start.set_sensitive(connected && !busy && startable);
            engine.set_sensitive(connected && !busy && startable);
            stop.set_sensitive(connected && !busy && stoppable);
            edit.set_sensitive(connected && !busy && ready && !editing.get());
            let show_edit = connected && editing.get() && same_target;
            draft_scroll.set_visible(show_edit);
            edit_row.set_visible(show_edit);
            send.set_sensitive(show_edit && ready && !busy);
            cancel.set_sensitive(show_edit && !busy);
            release.set_visible(update.can_release);
            release.set_sensitive(update.can_release);
            let mut restore = false;
            {
                let mut held = focus_intent.borrow_mut();
                if let Some(intent) = held.as_mut() {
                    let active = parent.upgrade().is_some_and(|w| w.is_active());
                    let observed_version = if clear_draft { intent.version } else { version.get() };
                    match focus_decision(intent, &update.progress, stamp, current.map(|c| c.state), connected, active, observed_version, ready && edit.is_sensitive()) {
                        FocusDecision::Cancel => *held = None,
                        FocusDecision::Wait => { if clear_draft { intent.version = version.get(); } },
                        FocusDecision::Restore => { *held = None; restore = true; },
                    }
                }
            }
            rendering.set(false);
            if restore { edit.grab_focus(); }
            let label = match (&update.connection, current) {
                (Connection::Connecting, _) => "接続中".to_string(),
                (Connection::Disconnected, _) => "接続が切断されました".to_string(),
                (Connection::AuthorizationRequired, _) => "認証が必要です".to_string(),
                (_, Some(c)) if c.engines.is_empty() && matches!(c.state, State::Uncreated | State::Stopped) => "直接起動できる Claude Code / Codex がありません。通常の端末で利用してください。".to_string(),
                (_, Some(c)) => format!(
                    "{}　{}",
                    state_label(c.state),
                    c.binding
                        .as_ref()
                        .map(|b| format!(
                            "{} / {}",
                            engine_label(b.engine),
                            &b.run_id.to_string()[..8]
                        ))
                        .unwrap_or_else(|| "専用対象なし".to_string())
                ),
                _ => "状態を取得中".to_string(),
            };
            status.set_text(&label);
            feedback.set_text(match update.progress {
                Progress::Idle => "",
                Progress::Pending => "処理中…",
                Progress::Unknown => "結果不明です。現在の状態と結果を確認中です。",
                Progress::Rejected(Rejection::Capacity) => "混み合っています。しばらくしてから操作してください。",
                Progress::Rejected(Rejection::Changed) => "対象や状態が変わりました。更新して操作し直してください。",
                Progress::Rejected(Rejection::Invalid) => "入力内容を確認してください。本文は 4 KiB 以内で入力できます。",
                Progress::Complete {
                    outcome: Outcome::Started,
                    ..
                } => "開始しました。",
                Progress::Complete {
                    outcome: Outcome::Stopped,
                    ..
                } => "停止しました。",
                Progress::Complete {
                    outcome: Outcome::Sent,
                    ..
                } => "送信しました。",
                Progress::Complete {
                    outcome: Outcome::NotSent,
                    ..
                } => "送信されませんでした。",
                Progress::Complete {
                    outcome: Outcome::Partial,
                    ..
                } => "一部が書き込まれました。端末で確認してください。",
                Progress::Complete {
                    outcome: Outcome::Failed,
                    ..
                } => "操作に失敗しました。",
                Progress::Complete {
                    outcome: Outcome::Unknown,
                    ..
                } => "結果不明です。",
            });
            if previous_view.as_ref() != Some(&update.transcript) {
                render(
                    &conversation_status,
                    &transcript,
                    &refresh,
                    &update.transcript,
                );
                previous_view = Some(update.transcript.clone());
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
    window
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sent_receipt_waits_for_same_target_and_unchanged_draft_even_after_reconnect() {
        use dedicated_actions::{Progress, Stamp};
        let id = |n| uuid::Uuid::from_u128(n);
        let sent = Stamp {
            connection: 1,
            ticket: Some(id(5)),
            boot: id(1),
            revision: Some(id(2)),
            run: Some(id(3)),
            actor: Some(id(4)),
        };
        let progress = Progress::Complete {
            outcome: Outcome::Sent,
            draft: Some(9),
            stamp: sent.clone(),
        };
        let target = (sent.boot, sent.revision, sent.run, sent.actor);
        let mut observed = sent.clone();
        observed.connection = 2;
        observed.ticket = Some(id(6));
        observed.actor = None;
        assert!(!should_clear_draft(
            &progress,
            Some(&observed),
            Some(&target),
            9
        ));
        observed.actor = sent.actor;
        assert!(!should_clear_draft(
            &progress,
            Some(&observed),
            Some(&target),
            10
        ));
        assert!(should_clear_draft(
            &progress,
            Some(&observed),
            Some(&target),
            9
        ));
        observed.boot = id(7);
        assert!(!should_clear_draft(
            &progress,
            Some(&observed),
            Some(&target),
            9
        ));
    }
    #[test]
    fn focus_intent_follows_send_through_observation_and_cancels_on_user_or_target_change() {
        use dedicated_actions::{Progress, Stamp};
        let id = |n| uuid::Uuid::from_u128(n);
        let stamp = Stamp {
            connection: 1,
            ticket: Some(id(5)),
            boot: id(1),
            revision: Some(id(2)),
            run: Some(id(3)),
            actor: Some(id(4)),
        };
        let mut intent = FocusIntent {
            stamp: stamp.clone(),
            draft: 7,
            version: 7,
            sent: false,
        };
        assert_eq!(
            focus_decision(
                &mut intent,
                &Progress::Pending,
                Some(&stamp),
                Some(State::Ready),
                true,
                true,
                7,
                false
            ),
            FocusDecision::Wait
        );
        let mut observing = stamp.clone();
        observing.actor = None;
        assert_eq!(
            focus_decision(
                &mut intent,
                &Progress::Pending,
                Some(&observing),
                Some(State::Observing),
                true,
                true,
                7,
                false
            ),
            FocusDecision::Wait
        );
        let sent = Progress::Complete {
            outcome: Outcome::Sent,
            draft: Some(7),
            stamp: stamp.clone(),
        };
        assert_eq!(
            focus_decision(
                &mut intent,
                &sent,
                Some(&observing),
                Some(State::Observing),
                true,
                true,
                7,
                false
            ),
            FocusDecision::Wait
        );
        assert_eq!(
            focus_decision(
                &mut intent,
                &sent,
                Some(&stamp),
                Some(State::Ready),
                true,
                true,
                7,
                true
            ),
            FocusDecision::Restore
        );
        assert_eq!(
            focus_decision(
                &mut intent,
                &sent,
                Some(&stamp),
                Some(State::Ready),
                true,
                false,
                7,
                true
            ),
            FocusDecision::Cancel
        );
        assert_eq!(
            focus_decision(
                &mut intent,
                &sent,
                Some(&stamp),
                Some(State::Ready),
                true,
                true,
                8,
                true
            ),
            FocusDecision::Cancel
        );
        let mut other = stamp.clone();
        other.actor = Some(id(9));
        assert_eq!(
            focus_decision(
                &mut intent,
                &sent,
                Some(&other),
                Some(State::Ready),
                true,
                true,
                7,
                true
            ),
            FocusDecision::Cancel
        );
    }
    #[test]
    fn dedicated_or_all_three_fixed_ids_are_accepted() {
        let url = ["--url".to_string(), "http://127.0.0.1:8080".to_string()];
        assert!(Options::parse(&url).unwrap().target.is_none());
        let mut fixed = url.to_vec();
        for (flag, id) in [
            ("--workspace", "11111111-1111-4111-8111-111111111111"),
            ("--pane", "22222222-2222-4222-8222-222222222222"),
            ("--run", "33333333-3333-4333-8333-333333333333"),
        ] {
            fixed.push(flag.into());
            fixed.push(id.into());
        }
        assert!(Options::parse(&fixed).unwrap().target.is_some());
        fixed.truncate(6);
        assert!(Options::parse(&fixed).is_err());
    }
}

fn engine_label(engine: Engine) -> &'static str {
    match engine {
        Engine::Claude => "Claude Code",
        Engine::Codex => "Codex",
    }
}
fn state_label(state: State) -> &'static str {
    match state {
        State::Uncreated => "未作成",
        State::Starting => "開始中",
        State::Observing => "状態を確認中",
        State::Ready => "入力できます",
        State::Unavailable => "作業中または確認待ち。専用端末で状態を確認してください",
        State::Stopping => "停止中",
        State::Stopped => "停止済み",
        State::Changed => "対象が変わりました。専用端末で確認してください",
        State::Unknown => "状態を確認できません",
    }
}

#[derive(Clone)]
struct FocusIntent {
    stamp: dedicated_actions::Stamp,
    draft: u64,
    version: u64,
    sent: bool,
}
#[derive(Debug, PartialEq, Eq)]
enum FocusDecision {
    Cancel,
    Wait,
    Restore,
}
fn focus_decision(
    intent: &mut FocusIntent,
    progress: &dedicated_actions::Progress,
    current: Option<&dedicated_actions::Stamp>,
    state: Option<State>,
    connected: bool,
    active: bool,
    version: u64,
    can_edit: bool,
) -> FocusDecision {
    let Some(now) = current else {
        return FocusDecision::Cancel;
    };
    let original = &intent.stamp;
    if !connected
        || !active
        || now.connection != original.connection
        || now.boot != original.boot
        || now.revision != original.revision
        || now.run != original.run
        || now.actor.is_some_and(|a| Some(a) != original.actor)
        || (now.actor.is_none() && state != Some(State::Observing))
        || matches!(
            state,
            Some(State::Changed | State::Stopped | State::Uncreated)
        )
        || version != intent.version
    {
        return FocusDecision::Cancel;
    }
    match progress {
        dedicated_actions::Progress::Pending | dedicated_actions::Progress::Unknown => {}
        dedicated_actions::Progress::Complete {
            outcome: Outcome::Sent,
            draft: Some(draft),
            stamp,
        } if *draft == intent.draft && stamp == original => intent.sent = true,
        dedicated_actions::Progress::Idle if !intent.sent => {}
        dedicated_actions::Progress::Complete { stamp, .. }
            if !intent.sent && stamp.ticket != original.ticket => {}
        _ => return FocusDecision::Cancel,
    }
    if intent.sent && now.actor == original.actor && can_edit {
        FocusDecision::Restore
    } else {
        FocusDecision::Wait
    }
}

type DraftTarget = (
    uuid::Uuid,
    Option<uuid::Uuid>,
    Option<uuid::Uuid>,
    Option<uuid::Uuid>,
);
fn should_clear_draft(
    progress: &dedicated_actions::Progress,
    current: Option<&dedicated_actions::Stamp>,
    target: Option<&DraftTarget>,
    version: u64,
) -> bool {
    let dedicated_actions::Progress::Complete {
        outcome: Outcome::Sent,
        draft: Some(sent),
        stamp,
    } = progress
    else {
        return false;
    };
    let Some(current) = current else { return false };
    let key = (stamp.boot, stamp.revision, stamp.run, stamp.actor);
    *sent == version
        && stamp.actor.is_some()
        && target == Some(&key)
        && (current.boot, current.revision, current.run, current.actor) == key
}
