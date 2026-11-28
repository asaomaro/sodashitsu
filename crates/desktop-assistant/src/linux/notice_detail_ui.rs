use super::*;
use sodashitsu_desktop_assistant::{
    notice_detail::{Attempt, Detail, Key, Receipt},
    notices::detail::{Failure, Operation, Request},
};
use sodashitsu_protocol::notifications::reply;
use std::cell::RefCell;

async fn call(
    owner: &Launcher,
    selection: Selection,
    row: Row,
    operation: Operation,
) -> Result<serde_json::Value, Failure> {
    let (response, rx) = oneshot::channel();
    owner
        .actions
        .try_send(Action::Detail(Request {
            selection,
            row,
            operation,
            response,
        }))
        .map_err(|_| Failure::Uncertain)?;
    rx.await.unwrap_or(Err(Failure::Uncertain))
}
fn target(a: Attempt) -> reply::Target {
    reply::Target {
        workspace_id: a.key.workspace_id,
        pane_id: a.key.pane_id,
        run_id: a.key.run_id,
        notice_id: a.key.notice_id,
        agent_id: a.agent_id,
        attempt_id: a.attempt_id,
    }
}
fn confirm(parent: &gtk::Window, message: &str) -> bool {
    let dialog = gtk::MessageDialog::new(
        Some(parent),
        gtk::DialogFlags::MODAL,
        gtk::MessageType::Question,
        gtk::ButtonsType::YesNo,
        message,
    );
    let yes = dialog.run() == gtk::ResponseType::Yes;
    dialog.close();
    yes
}
fn editor_text(buffer: &gtk::TextBuffer) -> String {
    buffer
        .text(&buffer.start_iter(), &buffer.end_iter(), true)
        .map(|text| text.to_string())
        .unwrap_or_default()
}
fn receipt_text(value: &serde_json::Value) -> (String, Receipt) {
    let (message, receipt) = match value["state"].as_str() {
        Some("pending") => ("送信結果を確認中…", Receipt::Pending),
        Some("written") => ("端末に送信済み", Receipt::Written),
        Some("unwritten") => ("送信できませんでした。", Receipt::Unwritten),
        Some("partial") => (
            "一部送信。対象端末を確認してください。",
            Receipt::Partial(value["bytes"].as_u64().unwrap_or(0) as usize),
        ),
        Some("already_attempted") => (
            "この通知は送信を受け付け済みです。端末を確認してください。",
            Receipt::AlreadyAttempted,
        ),
        _ => ("結果不明。対象端末を確認してください。", Receipt::Unknown),
    };
    let message = if let Receipt::Partial(bytes) = receipt {
        format!("一部送信（端末への書込み {bytes} バイト）。対象端末を確認してください。")
    } else {
        message.to_owned()
    };
    (message, receipt)
}

pub(super) fn open(
    parent: &gtk::Window,
    _origin: &gtk::Button,
    selection: Selection,
    row: Row,
    owner: Rc<Launcher>,
) {
    if !owner.updates.borrow().owns(selection, row) {
        return;
    }
    let window = gtk::Window::builder()
        .title("作業要約・返信")
        .transient_for(parent)
        .default_width(600)
        .default_height(650)
        .build();
    let layout = gtk::Box::new(gtk::Orientation::Vertical, 8);
    layout.set_border_width(12);
    let heading = gtk::Label::new(Some(&format!(
        "作業要約・返信  ペイン {}  実行 {}",
        &row.pane_id.to_string()[..8],
        &row.run_id.to_string()[..8]
    )));
    heading.set_xalign(0.0);
    heading.set_selectable(true);
    heading.set_can_focus(true);
    layout.pack_start(&heading, false, false, 0);
    let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let summary = gtk::Label::new(Some("要約を取得中…"));
    summary.set_xalign(0.0);
    summary.set_selectable(true);
    summary.set_line_wrap(true);
    content.pack_start(&summary, false, false, 0);
    let original = gtk::Expander::new(Some("原文・詳細"));
    let sources = gtk::Label::new(None);
    sources.set_xalign(0.0);
    sources.set_selectable(true);
    sources.set_line_wrap(true);
    original.add(&sources);
    content.pack_start(&original, false, false, 0);
    let draft = gtk::Label::new(None);
    draft.set_xalign(0.0);
    draft.set_line_wrap(true);
    draft.set_selectable(true);
    content.pack_start(&draft, false, false, 0);
    let use_draft = gtk::Button::with_label("返信案を使う");
    content.pack_start(&use_draft, false, false, 0);
    let editor = gtk::TextView::new();
    if let Some(accessible) = editor.accessible() {
        accessible.set_name("返信本文");
    }
    editor.set_wrap_mode(gtk::WrapMode::WordChar);
    editor.set_size_request(-1, 120);
    content.pack_start(&editor, false, false, 0);
    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.set_line_wrap(true);
    content.pack_start(&status, false, false, 0);
    let send = gtk::Button::with_label("担当に送信");
    send.set_sensitive(false);
    content.pack_start(&send, false, false, 0);
    let open_run = gtk::Button::with_label("元の端末を確認");
    content.pack_start(&open_run, false, false, 0);
    let refresh = gtk::Button::with_label("再生成");
    content.pack_start(&refresh, false, false, 0);
    scroll.add(&content);
    layout.pack_start(&scroll, true, true, 0);
    let close = gtk::Button::with_label("閉じる");
    layout.pack_start(&close, false, false, 0);
    window.add(&layout);
    let state = Rc::new(RefCell::new(Detail::new(Key {
        workspace_id: selection.workspace_id,
        pane_id: row.pane_id,
        run_id: row.run_id,
        notice_id: row.notice_id,
    })));
    let busy = Rc::new(Cell::new(false));
    let subscription = Rc::new(Cell::new(None::<Uuid>));
    let last_epoch = Rc::new(Cell::new(owner.updates.borrow().source_epoch));
    let alive = Rc::new(Cell::new(true));
    let buffer = editor.buffer().expect("text view buffer");
    {
        let (state, buffer, window) = (state.clone(), buffer.clone(), window.clone());
        use_draft.connect_clicked(move |_| {
            let current = editor_text(&buffer);
            let (generation, generated) = {
                let s = state.borrow();
                (s.generation, s.generated.clone())
            };
            let replace =
                current.is_empty() || confirm(&window, "編集欄を返信案で置き換えますか？");
            let mut s = state.borrow_mut();
            if replace
                && s.generation == generation
                && s.generated == generated
                && editor_text(&buffer) == current
            {
                s.text = current;
                if s.use_generated(true) {
                    buffer.set_text(&s.text);
                }
            }
        });
    }
    {
        let (state, buffer, owner, status, send, busy, last_epoch) = (
            state.clone(),
            buffer.clone(),
            owner.clone(),
            status.clone(),
            send.clone(),
            busy.clone(),
            last_epoch.clone(),
        );
        send.clone().connect_clicked(move |_| {
            if busy.get() {
                return;
            }
            let fresh = {
                let update = owner.updates.borrow();
                update.owns(selection, row) && update.source_epoch == last_epoch.get()
            };
            if !fresh {
                state.borrow_mut().invalidate();
                send.set_sensitive(false);
                status.set_label("通知または資料が変わりました。");
                return;
            }
            let mut s = state.borrow_mut();
            s.text = editor_text(&buffer);
            let Ok(id) = sodashitsu_domain::new_id() else {
                status.set_label("試行 ID を作れませんでした。");
                return;
            };
            let Some((attempt, text)) = s.begin_send(id) else {
                return;
            };
            drop(s);
            send.set_sensitive(false);
            busy.set(true);
            status.set_label("送信中…");
            let (state, owner, status, busy, send) = (
                state.clone(),
                owner.clone(),
                status.clone(),
                busy.clone(),
                send.clone(),
            );
            glib::MainContext::default().spawn_local(async move {
                let result = call(
                    &owner,
                    selection,
                    row,
                    Operation::Reply {
                        target: target(attempt),
                        text,
                    },
                )
                .await;
                busy.set(false);
                match result {
                    Ok(value) => {
                        let (message, receipt) = receipt_text(&value);
                        state.borrow_mut().apply_receipt(attempt, receipt);
                        status.set_label(&message);
                    }
                    Err(Failure::Rejected) => {
                        let mut s = state.borrow_mut();
                        s.attempt = None;
                        s.receipt = None;
                        status.set_label(
                            "送信は受け付けられませんでした。もう一度確認して送信できます。",
                        );
                        send.set_sensitive(
                            s.agent_id.is_some() && owner.updates.borrow().owns(selection, row),
                        );
                    }
                    Err(_) => {
                        state.borrow_mut().apply_receipt(attempt, Receipt::Unknown);
                        status.set_label("結果不明。対象端末を確認してください。");
                    }
                }
            });
        });
    }
    {
        let (state, owner, status, busy) =
            (state.clone(), owner.clone(), status.clone(), busy.clone());
        open_run.connect_clicked(move |_| {
            if busy.get() {
                return;
            }
            let Some(attempt) = state.borrow().attempt else {
                status.set_label("送信後に元の端末を確認できます。");
                return;
            };
            busy.set(true);
            let (owner, status, busy) = (owner.clone(), status.clone(), busy.clone());
            glib::MainContext::default().spawn_local(async move {
                let result = call(
                    &owner,
                    selection,
                    row,
                    Operation::Status {
                        target: target(attempt),
                    },
                )
                .await;
                busy.set(false);
                if result
                    .as_ref()
                    .ok()
                    .and_then(|v| v["can_open_run"].as_bool())
                    == Some(true)
                {
                    let action = owner.latest_action.get().wrapping_add(1);
                    owner.latest_action.set(action);
                    status.set_label(owner.launch_verified(selection, row, action));
                } else {
                    status.set_label("元の端末を確認できません。結果は不明のままです。");
                }
            });
        });
    }
    let fetch: Rc<dyn Fn(bool)> = {
        let (state, owner, summary, sources, draft, send, busy, alive, last_epoch, subscription) = (
            state.clone(),
            owner.clone(),
            summary.clone(),
            sources.clone(),
            draft.clone(),
            send.clone(),
            busy.clone(),
            alive.clone(),
            last_epoch.clone(),
            subscription.clone(),
        );
        Rc::new(move |refresh| {
            if busy.replace(true) {
                return;
            }
            if refresh {
                state.borrow_mut().invalidate();
                summary.set_label("要約を再生成中…");
                sources.set_label("");
                draft.set_label("");
                send.set_sensitive(false);
            }
            let generation = state.borrow().generation;
            let (
                state,
                owner,
                summary,
                sources,
                draft,
                send,
                busy,
                alive,
                last_epoch,
                subscription,
            ) = (
                state.clone(),
                owner.clone(),
                summary.clone(),
                sources.clone(),
                draft.clone(),
                send.clone(),
                busy.clone(),
                alive.clone(),
                last_epoch.clone(),
                subscription.clone(),
            );
            glib::MainContext::default().spawn_local(async move {
                if let Some(subscription_id) = subscription.take() {
                    unwatch(&owner, selection, row, subscription_id).await;
                }
                let watched = if let Ok(subscription_id) = sodashitsu_domain::new_id() {
                    let watched = call(
                        &owner,
                        selection,
                        row,
                        Operation::WatchSource { subscription_id },
                    )
                    .await
                    .is_ok();
                    if watched {
                        subscription.set(Some(subscription_id));
                    } else {
                        unwatch(&owner, selection, row, subscription_id).await;
                    }
                    watched
                } else {
                    false
                };
                if !alive.get() {
                    if let Some(subscription_id) = subscription.take() {
                        unwatch(&owner, selection, row, subscription_id).await;
                    }
                    busy.set(false);
                    return;
                }
                if !watched {
                    busy.set(false);
                    summary.set_label("資料の監視を開始できませんでした。");
                    return;
                }
                let result = call(&owner, selection, row, Operation::Summary { refresh }).await;
                busy.set(false);
                if !alive.get() {
                    return;
                }
                if let Ok(value) = result {
                    let status_value = value["status"].as_str().unwrap_or("error");
                    if !owner.updates.borrow().owns(selection, row)
                        || owner.updates.borrow().source_epoch != last_epoch.get()
                    {
                        return;
                    }
                    let Some(agent) = value["agent_id"]
                        .as_str()
                        .and_then(|s| Uuid::parse_str(s).ok())
                    else {
                        return;
                    };
                    let generated = if status_value == "ready" {
                        value["reply_draft"].as_str().map(str::to_owned)
                    } else {
                        None
                    };
                    if !state
                        .borrow_mut()
                        .set_generated(generation, agent, generated.clone())
                    {
                        return;
                    }
                    send.set_label(&format!("担当 {} に送信", &agent.to_string()[..8]));
                    send.set_sensitive(state.borrow().attempt.is_none());
                    if status_value == "ready" {
                        let mut text = value["headline"].as_str().unwrap_or("").to_owned();
                        for (key, label) in [
                            ("purpose", "目的"),
                            ("work", "実施内容"),
                            ("verification", "検証"),
                            ("remaining", "残る課題"),
                            ("decisions", "判断事項"),
                        ] {
                            if let Some(section) = value["sections"][key]["text"].as_str() {
                                let refs = value["sections"][key]["source_refs"]
                                    .as_array()
                                    .map(|items| {
                                        items
                                            .iter()
                                            .filter_map(|v| v.as_str())
                                            .collect::<Vec<_>>()
                                            .join(", ")
                                    })
                                    .unwrap_or_default();
                                text.push_str(&format!("\n\n{label} [{refs}]\n{section}"));
                            }
                        }
                        summary.set_label(&text);
                        draft.set_label(
                            &generated
                                .map(|s| format!("返信案\n{s}"))
                                .unwrap_or_default(),
                        );
                        let mut original = String::new();
                        if value["sources"]["partial"] == true {
                            original.push_str("資料は一部のみです。\n");
                        }
                        if value["sources"]["conversation_available"] == false {
                            original.push_str("会話は取得できませんでした。\n");
                        }
                        if value["sources"]["earlier_omitted"] == true {
                            original.push_str("以前の会話は省略されています。\n");
                        }
                        if let Some(items) = value["sources"]["items"].as_array() {
                            for item in items {
                                original.push_str(&format!(
                                    "\n{}{}{}\n{}\n",
                                    item["id"].as_str().unwrap_or(""),
                                    if item["stale"] == true {
                                        "（古い）"
                                    } else {
                                        ""
                                    },
                                    if item["truncated"] == true {
                                        "（一部）"
                                    } else {
                                        ""
                                    },
                                    item["text"].as_str().unwrap_or("")
                                ));
                            }
                        }
                        sources.set_label(&original);
                    } else {
                        sources.set_label("");
                        draft.set_label("");
                        summary.set_label(match status_value {
                            "disabled" => "通知の要約は無効です。",
                            "waiting" => "要約を待機中…",
                            "summarizing" => "要約を生成中…",
                            _ => "要約を取得できませんでした。",
                        });
                    }
                } else {
                    state.borrow_mut().invalidate();
                    sources.set_label("");
                    draft.set_label("");
                    send.set_sensitive(false);
                    summary.set_label("要約を取得できませんでした。");
                }
            });
        })
    };
    {
        let fetch = fetch.clone();
        refresh.connect_clicked(move |_| fetch(true));
    }
    {
        let (state, buffer, window, alive, owner, subscription) = (
            state.clone(),
            buffer.clone(),
            window.clone(),
            alive.clone(),
            owner.clone(),
            subscription.clone(),
        );
        window.clone().connect_delete_event(move |_, _| {
            if !editor_text(&buffer).is_empty() && !confirm(&window, "下書きを破棄して閉じますか？")
            {
                return glib::Propagation::Stop;
            }
            alive.set(false);
            if let Some(subscription_id) = subscription.take() {
                let owner = owner.clone();
                glib::MainContext::default().spawn_local(async move {
                    unwatch(&owner, selection, row, subscription_id).await;
                });
            }
            let button = owner
                .focus_rows
                .borrow()
                .get(&row.notice_id)
                .and_then(|weak| weak.upgrade());
            if let Some(button) = button {
                button.grab_focus();
            } else {
                owner.focus_heading.grab_focus();
            }
            state.borrow_mut().invalidate();
            glib::Propagation::Proceed
        });
    }
    {
        let window = window.clone();
        close.connect_clicked(move |_| window.close());
    }
    {
        let (state, owner, summary, sources, draft, send, alive, last_epoch) = (
            state.clone(),
            owner.clone(),
            summary.clone(),
            sources.clone(),
            draft.clone(),
            send.clone(),
            alive.clone(),
            last_epoch.clone(),
        );
        let mut updates = owner.updates.clone();
        glib::MainContext::default().spawn_local(async move {
            updates.borrow_and_update();
            while alive.get() && updates.changed().await.is_ok() {
                let update = updates.borrow_and_update().clone();
                if update.source_epoch != last_epoch.get() || !update.owns(selection, row) {
                    last_epoch.set(update.source_epoch);
                    state.borrow_mut().invalidate();
                    summary.set_label("通知または資料が変わりました。要約は表示できません。");
                    sources.set_label("");
                    draft.set_label("");
                    send.set_sensitive(false);
                }
            }
        });
    }
    {
        let (state, owner, status, busy, alive, fetch, summary) = (
            state.clone(),
            owner.clone(),
            status.clone(),
            busy.clone(),
            alive.clone(),
            fetch.clone(),
            summary.clone(),
        );
        glib::MainContext::default().spawn_local(async move {
            while alive.get() {
                glib::timeout_future_seconds(2).await;
                if !alive.get() || busy.get() {
                    continue;
                }
                let attempt = {
                    let s = state.borrow();
                    if matches!(s.receipt, Some(Receipt::Pending | Receipt::Unknown)) {
                        s.attempt
                    } else {
                        None
                    }
                };
                if let Some(attempt) = attempt {
                    busy.set(true);
                    let result = call(
                        &owner,
                        selection,
                        row,
                        Operation::Status {
                            target: target(attempt),
                        },
                    )
                    .await;
                    busy.set(false);
                    if !alive.get() {
                        break;
                    }
                    match result {
                        Ok(value) => {
                            let (message, receipt) = receipt_text(&value);
                            state.borrow_mut().apply_receipt(attempt, receipt);
                            status.set_label(&message);
                        }
                        Err(_) => {
                            state.borrow_mut().apply_receipt(attempt, Receipt::Unknown);
                            status.set_label("結果不明。対象端末を確認してください。");
                        }
                    }
                } else if owner.updates.borrow().owns(selection, row)
                    && matches!(summary.text().as_str(), "要約を待機中…" | "要約を生成中…")
                {
                    fetch(false);
                }
            }
        });
    }
    {
        let window = window.clone();
        window.clone().connect_key_press_event(move |_, event| {
            if event.keyval() == gtk::gdk::keys::constants::Escape {
                window.close();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
    }
    // Assign focus after mapping, when GTK can focus a child of the new toplevel.
    {
        let heading = heading.clone();
        window.connect_map(move |window| {
            gtk::prelude::GtkWindowExt::set_focus(window, Some(&heading));
            heading.grab_focus();
        });
    }
    window.show_all();
    window.present();
    fetch(false);
}

/// A single bounded worker serves the currently visible rows. It never occupies
/// the foreground request slot used for explicit replies and receipt lookups.
pub(super) fn follow_headlines(owner: Rc<Launcher>) {
    glib::MainContext::default().spawn_local(async move {
        use std::collections::{HashMap, VecDeque};
        let mut epoch = None;
        let mut queue = VecDeque::new();
        let mut watches: HashMap<Uuid, (Selection, Row)> = HashMap::new();
        let mut cleanup = VecDeque::new();
        while owner.alive.get() {
            let snapshot = owner.updates.borrow().clone();
            let enabled = snapshot
                .settings
                .as_ref()
                .and_then(|s| s.settings.as_ref())
                .is_some_and(|s| s.notification_summary);
            let current_epoch = snapshot
                .selection
                .map(|selection| (selection, snapshot.source_epoch, enabled));
            if current_epoch != epoch || !matches!(snapshot.view, View::Connected { .. }) {
                cleanup.extend(watches.drain());
                queue.clear();
                epoch = current_epoch;
                if enabled
                    && let (Some(selection), View::Connected { waiting, .. }) =
                        (snapshot.selection, &snapshot.view)
                {
                    queue.extend(notices::headline_rows(waiting).map(|row| (selection, row)));
                }
            }
            if let Some((subscription_id, (selection, row))) = cleanup.pop_front() {
                unwatch(&owner, selection, row, subscription_id).await;
                continue;
            }
            let Some((selection, row)) = queue.pop_front() else {
                glib::timeout_future_seconds(1).await;
                continue;
            };
            if !owner.updates.borrow().owns(selection, row) {
                continue;
            }
            if !watches
                .values()
                .any(|(_, watched)| watched.notice_id == row.notice_id)
            {
                let Ok(subscription_id) = sodashitsu_domain::new_id() else {
                    continue;
                };
                if background(
                    &owner,
                    selection,
                    row,
                    Operation::WatchSource { subscription_id },
                )
                .await
                .is_err()
                {
                    unwatch(&owner, selection, row, subscription_id).await;
                    queue.push_back((selection, row));
                    glib::timeout_future_seconds(1).await;
                    continue;
                }
                watches.insert(subscription_id, (selection, row));
            }
            let result = background(
                &owner,
                selection,
                row,
                Operation::Summary { refresh: false },
            )
            .await;
            let fresh = {
                let current = owner.updates.borrow();
                current.owns(selection, row)
                    && Some((selection, current.source_epoch, enabled)) == epoch
            };
            if !fresh {
                continue;
            }
            match result {
                Ok(value) if value["status"] == "ready" => {
                    if let Some(headline) = value["headline"].as_str() {
                        owner
                            .headlines
                            .borrow_mut()
                            .insert(row.notice_id, headline.to_owned());
                        if let Some(label) = owner
                            .headline_labels
                            .borrow()
                            .get(&row.notice_id)
                            .and_then(|label| label.upgrade())
                        {
                            label.set_label(&format!("{} — {}", label.text(), headline));
                        }
                    }
                }
                Ok(value) if value["status"] == "waiting" || value["status"] == "summarizing" => {
                    queue.push_back((selection, row));
                    glib::timeout_future_seconds(1).await;
                }
                Err(Failure::Rejected | Failure::Uncertain) => {
                    queue.push_back((selection, row));
                    glib::timeout_future_seconds(1).await;
                }
                _ => {}
            }
        }
    });
}

async fn background(
    owner: &Launcher,
    selection: Selection,
    row: Row,
    operation: Operation,
) -> Result<serde_json::Value, Failure> {
    let (response, receiver) = oneshot::channel();
    owner
        .actions
        .try_send(Action::BackgroundDetail(Request {
            selection,
            row,
            operation,
            response,
        }))
        .map_err(|_| Failure::Uncertain)?;
    receiver.await.unwrap_or(Err(Failure::Uncertain))
}

async fn unwatch(owner: &Launcher, selection: Selection, row: Row, subscription_id: Uuid) {
    while owner.alive.get() {
        if background(
            owner,
            selection,
            row,
            Operation::UnwatchSource { subscription_id },
        )
        .await
        .is_ok()
        {
            return;
        }
        glib::timeout_future_seconds(1).await;
    }
}
