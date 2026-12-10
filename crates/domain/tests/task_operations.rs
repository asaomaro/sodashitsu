use sodashitsu_domain::*;
use uuid::Uuid;
fn initial() -> (SessionDocument, TaskPane) {
    let mut w = Workspace::single("/tmp/workspace".into(), "/bin/sh".into()).unwrap();
    w.project_dir = Some("/tmp/project".into());
    let target = TaskPane {
        workspace_id: w.id,
        tab_id: w.active_tab_id,
        pane_id: w.tabs[0].focused_pane_id,
        project_dir: "/tmp/project".into(),
    };
    let mut s = Snapshot::empty(0);
    s.focus = Some(Focus {
        workspace_id: w.id,
        tab_id: w.active_tab_id,
        pane_id: w.tabs[0].focused_pane_id,
    });
    s.workspaces.push(w);
    (SessionDocument::new(s).unwrap(), target)
}
#[test]
fn task_pane_is_adjacent_new_uuid_and_original_document_unchanged() {
    let (doc, target) = initial();
    let anchor = target.pane_id;
    let before = serde_json::to_vec(&doc).unwrap();
    let change = doc.plan_task_pane(target, 7).unwrap();
    assert_eq!(serde_json::to_vec(&doc).unwrap(), before);
    assert_eq!(change.added.len(), 1);
    assert!(change.removed.is_empty());
    let pane = &change.added[0];
    assert!(!pane.id.is_nil());
    assert_ne!(pane.id, anchor);
    assert_eq!(pane.content.terminal(), Some(("/tmp/project", "/bin/sh")));
    assert_eq!(change.document.snapshot().saved_ms, 7);
    let tab = &change.document.snapshot().workspaces[0].tabs[0];
    assert_eq!(tab.panes.len(), 2);
    match &tab.layout {
        Layout::Split {
            id,
            direction,
            ratio,
            first,
            second,
        } => {
            assert_ne!(*id, pane.id);
            assert_ne!(*id, anchor);
            assert_eq!(*direction, Direction::Right);
            assert_eq!(*ratio, 0.5);
            assert_eq!(**first, Layout::Pane { pane_id: anchor });
            assert_eq!(**second, Layout::Pane { pane_id: pane.id });
        }
        _ => panic!("expected adjacent task split"),
    }
    let bytes = serde_json::to_vec(&change.document).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("prompt"));
    assert_eq!(SessionDocument::parse(&bytes).unwrap(), change.document);
}
#[test]
fn background_task_keeps_other_workspace_focus_and_target_tab_focus() {
    let (doc, target) = initial();
    let mut snapshot = doc.snapshot().clone();
    let other = Workspace::single("/tmp/other".into(), "/bin/sh".into()).unwrap();
    snapshot.focus = Some(Focus {
        workspace_id: other.id,
        tab_id: other.active_tab_id,
        pane_id: other.tabs[0].focused_pane_id,
    });
    snapshot.workspaces.push(other);
    let doc = SessionDocument::new(snapshot).unwrap();
    let before = doc.snapshot();
    let change = doc.plan_task_pane(target, 1).unwrap();
    let after = change.document.snapshot();
    assert_eq!(before.focus, after.focus);
    assert_eq!(
        before.workspaces[0].active_tab_id,
        after.workspaces[0].active_tab_id
    );
    assert_eq!(
        before.workspaces[0].tabs[0].focused_pane_id,
        after.workspaces[0].tabs[0].focused_pane_id
    );
    assert_eq!(before.workspaces[1], after.workspaces[1]);
}
#[test]
fn background_task_does_not_switch_active_tab_or_sibling_pane_focus() {
    let (doc, mut target) = initial();
    let added = doc
        .plan(
            Edit::AddTab {
                workspace_id: target.workspace_id,
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            },
            1,
        )
        .unwrap()
        .document;
    let original_focus = added.snapshot().focus.clone();
    let active = added.snapshot().workspaces[0].active_tab_id;
    let split = added
        .plan(
            Edit::SplitPane {
                pane_id: target.pane_id,
                direction: Direction::Down,
                ratio: 0.5,
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            },
            2,
        )
        .unwrap()
        .document;
    let sibling = split.snapshot().workspaces[0].tabs[0].focused_pane_id;
    let mut s = split.snapshot().clone();
    s.focus = original_focus;
    s.workspaces[0].active_tab_id = active;
    s.workspaces[0].tabs[0].zoomed_pane_id = Some(sibling);
    let doc = SessionDocument::new(s).unwrap();
    target.pane_id = doc.snapshot().workspaces[0].tabs[0].panes[0].id;
    let change = doc.plan_task_pane(target, 3).unwrap();
    assert_eq!(doc.snapshot().focus, change.document.snapshot().focus);
    assert_eq!(
        change.document.snapshot().workspaces[0].active_tab_id,
        active
    );
    assert_eq!(
        change.document.snapshot().workspaces[0].tabs[0].focused_pane_id,
        sibling
    );
    assert_eq!(
        change.document.snapshot().workspaces[0].tabs[0].zoomed_pane_id,
        None
    );
}
#[test]
fn app_anchor_can_get_a_terminal_sibling_without_changing_app_binding() {
    let (doc, target) = initial();
    let app = doc
        .plan_app(
            AppEdit::Create {
                workspace_id: target.workspace_id,
                extension_key: "user:task-author".into(),
                label: "App".into(),
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            },
            1,
        )
        .unwrap()
        .document;
    let w = &app.snapshot().workspaces[0];
    let tab = w.tabs.iter().find(|t| t.id == w.active_tab_id).unwrap();
    let original = tab
        .panes
        .iter()
        .find(|p| matches!(p.content, PaneContent::App { .. }))
        .unwrap()
        .clone();
    let focused = tab.focused_pane_id;
    let change = app
        .plan_task_pane(
            TaskPane {
                workspace_id: w.id,
                tab_id: tab.id,
                pane_id: original.id,
                project_dir: "/tmp/project".into(),
            },
            2,
        )
        .unwrap();
    let changed = &change.document.snapshot().workspaces[0].tabs[1];
    assert_eq!(
        changed.panes.iter().find(|p| p.id == original.id),
        Some(&original)
    );
    assert_eq!(change.added.len(), 1);
    assert!(change.added[0].content.terminal().is_some());
    assert_eq!(changed.focused_pane_id, focused);
}
#[test]
fn wrong_workspace_tab_project_or_missing_anchor_rejects_without_mutation() {
    for field in ["workspace", "tab", "project", "pane"] {
        let (doc, mut target) = initial();
        let bytes = serde_json::to_vec(&doc).unwrap();
        match field {
            "workspace" => target.workspace_id = new_id().unwrap(),
            "tab" => target.tab_id = new_id().unwrap(),
            "pane" => target.pane_id = new_id().unwrap(),
            _ => target.project_dir = "/tmp/other".into(),
        }
        assert!(doc.plan_task_pane(target, 1).is_err());
        assert_eq!(serde_json::to_vec(&doc).unwrap(), bytes);
    }
    let (doc, target) = initial();
    let mut s = doc.snapshot().clone();
    s.workspaces[0].project_dir = None;
    let doc = SessionDocument::new(s).unwrap();
    assert!(matches!(
        doc.plan_task_pane(target, 1),
        Err(EditError::Conflict)
    ));
}
fn balanced(ids: &[Uuid]) -> Layout {
    if ids.len() == 1 {
        Layout::Pane { pane_id: ids[0] }
    } else {
        let n = ids.len() / 2;
        Layout::Split {
            id: new_id().unwrap(),
            direction: Direction::Right,
            ratio: 0.5,
            first: Box::new(balanced(&ids[..n])),
            second: Box::new(balanced(&ids[n..])),
        }
    }
}
#[test]
fn pane_limit_rejects_65th_task_and_keeps_existing_topology() {
    let (doc, target) = initial();
    let mut s = doc.snapshot().clone();
    let tab = &mut s.workspaces[0].tabs[0];
    while tab.panes.len() < MAX_PANES {
        tab.panes.push(Pane {
            id: new_id().unwrap(),
            label: None,
            content: PaneContent::Terminal {
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            },
        });
    }
    tab.layout = balanced(&tab.panes.iter().map(|p| p.id).collect::<Vec<_>>());
    let doc = SessionDocument::new(s).unwrap();
    let before = serde_json::to_vec(&doc).unwrap();
    assert!(matches!(
        doc.plan_task_pane(target, 1),
        Err(EditError::Limit)
    ));
    assert_eq!(serde_json::to_vec(&doc).unwrap(), before);
}
#[test]
fn public_edit_does_not_accept_task_intent_or_internal_launch_parameters() {
    assert!(serde_json::from_str::<Edit>(r#"{"op":"task_pane","workspace_id":"00000000-0000-4000-8000-000000000001","task_file":"task.md"}"#).is_err());
    let (_, target) = initial();
    let value = serde_json::json!({"op":"split_pane","pane_id":target.pane_id,"direction":"right","ratio":0.5,"cwd":"/tmp","shell":"/bin/sh","task_id":target.pane_id,"args":["prompt"]});
    assert!(serde_json::from_value::<Edit>(value).is_err());
}

#[test]
fn layout_depth_limit_rejects_task_without_mutating_deep_valid_document() {
    let (mut doc, target) = initial();
    for _ in 1..MAX_LAYOUT_DEPTH {
        doc = doc
            .plan(
                Edit::SplitPane {
                    pane_id: target.pane_id,
                    direction: Direction::Right,
                    ratio: 0.5,
                    cwd: "/tmp".into(),
                    shell: "/bin/sh".into(),
                },
                1,
            )
            .unwrap()
            .document;
    }
    let before = serde_json::to_vec(&doc).unwrap();
    assert!(matches!(
        doc.plan_task_pane(target, 2),
        Err(EditError::Limit)
    ));
    assert_eq!(serde_json::to_vec(&doc).unwrap(), before);
}
