use gtk::prelude::*;
use sodashitsu_desktop_assistant::{
    materials::{MaterialMeta, MaterialStore},
    preferences::{Preferences, Store as PrefStore},
};
use std::{cell::RefCell, path::Path, process::ExitCode, rc::Rc};

const USAGE: &str = "Usage: soda-desktop-assistant materials [import <PATH> [--label NAME] | list | use <ID> | clear | remove <ID>]";

fn update_custom_material(next_id: Option<String>) -> Result<(), String> {
    let store = PrefStore::for_current_user().map_err(|_| "could not locate desktop settings")?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "could not start settings runtime")?;
    runtime.block_on(async {
        let current = store
            .load()
            .await
            .map_err(|_| "could not read desktop settings".to_owned())?;
        let mut candidate: Preferences = current.clone().unwrap_or_default();
        candidate.portrait.custom_material = next_id;
        store
            .save(current, candidate)
            .await
            .map_err(|_| "could not save desktop settings".to_owned())?;
        Ok(())
    })
}

pub(super) fn run(flags: &[String]) -> ExitCode {
    if flags.is_empty() {
        return run_gui();
    }
    let store = match MaterialStore::for_current_user() {
        Ok(store) => store,
        Err(err) => {
            eprintln!("materials: {err}");
            return ExitCode::from(1);
        }
    };
    match flags[0].as_str() {
        "list" if flags.len() == 1 => match store.list() {
            Ok(materials) => {
                println!("{}", serde_json::json!({ "materials": materials }));
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("materials list: {err}");
                ExitCode::from(1)
            }
        },
        "import" => {
            let mut path: Option<&str> = None;
            let mut label: Option<&str> = None;
            let mut i = 1;
            while i < flags.len() {
                match flags[i].as_str() {
                    "--label" => {
                        let Some(v) = flags.get(i + 1) else {
                            eprintln!("{USAGE}");
                            return ExitCode::from(2);
                        };
                        label = Some(v.as_str());
                        i += 2;
                    }
                    other if path.is_none() && !other.starts_with("--") => {
                        path = Some(other);
                        i += 1;
                    }
                    _ => {
                        eprintln!("{USAGE}");
                        return ExitCode::from(2);
                    }
                }
            }
            let Some(src) = path else {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            };
            match store.import(Path::new(src), label) {
                Ok(meta) => {
                    println!("{}", serde_json::json!(meta));
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("materials import: {err}");
                    ExitCode::from(2)
                }
            }
        }
        "use" if flags.len() == 2 => {
            let id = flags[1].as_str();
            if let Err(err) = store.load(id) {
                eprintln!("materials use: {err}");
                return ExitCode::from(2);
            }
            match update_custom_material(Some(id.to_owned())) {
                Ok(()) => {
                    println!("{}", serde_json::json!({ "custom_material": id }));
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("materials use: {err}");
                    ExitCode::from(1)
                }
            }
        }
        "clear" if flags.len() == 1 => match update_custom_material(None) {
            Ok(()) => {
                println!(
                    "{}",
                    serde_json::json!({ "custom_material": serde_json::Value::Null })
                );
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("materials clear: {err}");
                ExitCode::from(1)
            }
        },
        "remove" if flags.len() == 2 => {
            let id = flags[1].as_str();
            let removed = match store.remove(id) {
                Ok(meta) => meta,
                Err(err) => {
                    eprintln!("materials remove: {err}");
                    return ExitCode::from(2);
                }
            };
            if let Ok(prefs) = super::load_preferences()
                && prefs.portrait.custom_material.as_deref() == Some(id)
            {
                let _ = update_custom_material(None);
            }
            println!("{}", serde_json::json!({ "removed": removed.id }));
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn populate_list(list: &gtk::ListBox, items: &[MaterialMeta]) {
    for child in list.children() {
        list.remove(&child);
    }
    for item in items {
        let text = format!("{} ({:?}, {} bytes)", item.label, item.format, item.bytes);
        let row = gtk::ListBoxRow::new();
        let lbl = gtk::Label::new(Some(&text));
        lbl.set_xalign(0.0);
        row.add(&lbl);
        list.add(&row);
    }
    list.show_all();
}

fn run_gui() -> ExitCode {
    if gtk::init().is_err() {
        eprintln!("could not open the Linux desktop display");
        return ExitCode::from(1);
    }
    let store = match MaterialStore::for_current_user() {
        Ok(store) => Rc::new(store),
        Err(err) => {
            eprintln!("materials: {err}");
            return ExitCode::from(1);
        }
    };

    let window = gtk::Window::builder()
        .title("素材の取り込み")
        .default_width(480)
        .default_height(360)
        .build();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 10);
    root.set_border_width(12);

    let list = gtk::ListBox::new();
    let scroller = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    scroller.set_vexpand(true);
    scroller.add(&list);
    root.pack_start(&scroller, true, true, 0);

    let status = gtk::Label::new(Some("素材一覧を表示中"));
    status.set_xalign(0.0);
    root.pack_start(&status, false, false, 0);

    let items = Rc::new(RefCell::new(store.list().unwrap_or_default()));
    populate_list(&list, &items.borrow());

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let import_btn = gtk::Button::with_label("ファイルを取り込む…");
    let use_btn = gtk::Button::with_label("立ち絵に設定");
    let clear_btn = gtk::Button::with_label("組み込みに戻す");
    let remove_btn = gtk::Button::with_label("削除");
    let close_btn = gtk::Button::with_label("閉じる");
    for btn in [&import_btn, &use_btn, &clear_btn, &remove_btn, &close_btn] {
        actions.pack_start(btn, false, false, 0);
    }
    root.pack_start(&actions, false, false, 0);

    {
        let owner = window.downgrade();
        let store = Rc::clone(&store);
        let items = Rc::clone(&items);
        let list = list.clone();
        let status = status.clone();
        import_btn.connect_clicked(move |_| {
            let Some(parent) = owner.upgrade() else {
                return;
            };
            let dialog = gtk::FileChooserDialog::with_buttons(
                Some("素材ファイルを選ぶ"),
                Some(&parent),
                gtk::FileChooserAction::Open,
                &[
                    ("キャンセル", gtk::ResponseType::Cancel),
                    ("取り込む", gtk::ResponseType::Accept),
                ],
            );
            let resp = dialog.run();
            let chosen = if resp == gtk::ResponseType::Accept {
                dialog.filename()
            } else {
                None
            };
            dialog.close();
            let Some(path) = chosen else {
                status.set_text("取り込みを取り消しました");
                return;
            };
            match store.import(&path, None) {
                Ok(meta) => {
                    *items.borrow_mut() = store.list().unwrap_or_default();
                    populate_list(&list, &items.borrow());
                    status.set_text(&format!("取り込み完了: {}", meta.label));
                }
                Err(err) => {
                    status.set_text(&format!("取り込み失敗: {err}"));
                }
            }
        });
    }

    {
        let store = Rc::clone(&store);
        let items = Rc::clone(&items);
        let list = list.clone();
        let status = status.clone();
        use_btn.connect_clicked(move |_| {
            let Some(row) = list.selected_row() else {
                status.set_text("素材を選択してください");
                return;
            };
            let idx = row.index();
            let list_ref = items.borrow();
            let Some(meta) = usize::try_from(idx).ok().and_then(|i| list_ref.get(i)) else {
                return;
            };
            if let Err(err) = store.load(&meta.id) {
                status.set_text(&format!("設定失敗: {err}"));
                return;
            }
            match update_custom_material(Some(meta.id.clone())) {
                Ok(()) => status.set_text(&format!("立ち絵に設定しました: {}", meta.label)),
                Err(err) => status.set_text(&format!("設定保存失敗: {err}")),
            }
        });
    }

    {
        let status = status.clone();
        clear_btn.connect_clicked(move |_| match update_custom_material(None) {
            Ok(()) => status.set_text("組み込み立ち絵に戻しました"),
            Err(err) => status.set_text(&format!("設定保存失敗: {err}")),
        });
    }

    {
        let store = Rc::clone(&store);
        let items = Rc::clone(&items);
        let list = list.clone();
        let status = status.clone();
        remove_btn.connect_clicked(move |_| {
            let Some(row) = list.selected_row() else {
                status.set_text("削除する素材を選択してください");
                return;
            };
            let idx = row.index();
            let id = {
                let list_ref = items.borrow();
                usize::try_from(idx)
                    .ok()
                    .and_then(|i| list_ref.get(i))
                    .map(|m| m.id.clone())
            };
            let Some(id) = id else {
                return;
            };
            match store.remove(&id) {
                Ok(removed) => {
                    if let Ok(prefs) = super::load_preferences()
                        && prefs.portrait.custom_material.as_deref() == Some(id.as_str())
                    {
                        let _ = update_custom_material(None);
                    }
                    *items.borrow_mut() = store.list().unwrap_or_default();
                    populate_list(&list, &items.borrow());
                    status.set_text(&format!("削除しました: {}", removed.label));
                }
                Err(err) => status.set_text(&format!("削除失敗: {err}")),
            }
        });
    }

    {
        let owner = window.downgrade();
        close_btn.connect_clicked(move |_| {
            if let Some(win) = owner.upgrade() {
                win.close();
            }
        });
    }

    window.add(&root);
    window.connect_destroy(|_| gtk::main_quit());
    window.show_all();
    gtk::main();
    ExitCode::SUCCESS
}
