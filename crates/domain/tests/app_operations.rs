use sodashitsu_domain::*;
use uuid::Uuid;
fn initial() -> (SessionDocument, Uuid, Uuid, Uuid) {
    let w = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let (wid, tid, pid) = (w.id, w.tabs[0].id, w.tabs[0].panes[0].id);
    let mut s = Snapshot::empty(0);
    s.workspaces.push(w);
    (SessionDocument::new(s).unwrap(), wid, tid, pid)
}
fn add_view(doc: &SessionDocument, tab_id: Uuid, pane_id: Uuid, target: ViewTarget) -> Change {
    doc.plan_app(
        AppEdit::AddView {
            tab_id,
            pane_id,
            target,
            extension_key: "opaque:key".into(),
            view_id: "sidebar".into(),
            placement: ViewPlacement::Right,
        },
        2,
    )
    .unwrap()
}
fn tab(doc: &SessionDocument) -> &Tab {
    &doc.snapshot().workspaces[0].tabs[0]
}
#[test]
fn app_plan_creates_only_a_new_app_tab_and_never_a_fake_terminal() {
    let (doc, wid, tid, pid) = initial();
    let before = doc.to_json().unwrap();
    let change = doc
        .plan_app(
            AppEdit::Create {
                workspace_id: wid,
                extension_key: "opaque:key".into(),
            },
            7,
        )
        .unwrap();
    let EditOutcome::App {
        tab_id,
        pane_id,
        instance_id,
    } = change.outcome
    else {
        panic!("app outcome")
    };
    assert_ne!(tab_id, tid);
    assert_ne!(pane_id, pid);
    assert_ne!(instance_id, pane_id);
    assert_eq!(change.added.len(), 1);
    assert!(change.removed.is_empty());
    assert_eq!(change.added[0].content.terminal(), None);
    let PaneContent::App { binding } = &change.added[0].content else {
        panic!("app content")
    };
    assert_eq!(binding.id, instance_id);
    assert_eq!(binding.extension_key, "opaque:key");
    let s = change.document.snapshot();
    assert_eq!(s.saved_ms, 7);
    assert_eq!(s.workspaces[0].tabs.len(), 2);
    assert_eq!(s.workspaces[0].active_tab_id, tab_id);
    assert_eq!(s.focus.as_ref().unwrap().pane_id, pane_id);
    assert_eq!(tab(&change.document), tab(&doc));
    assert_eq!(doc.to_json().unwrap(), before);
    assert_eq!(
        SessionDocument::parse(&change.document.to_json().unwrap()).unwrap(),
        change.document
    );
}
#[test]
fn distinct_view_instances_move_and_remove_without_changing_panes_or_identity() {
    let (doc, _, tid, pid) = initial();
    let a = add_view(&doc, tid, pid, ViewTarget::Pane);
    let b = add_view(&a.document, tid, pid, ViewTarget::Pane);
    let views = &tab(&b.document).views;
    let (id_a, id_b) = (views[0].id, views[1].id);
    assert_ne!(id_a, id_b);
    let name = views[0].display_name();
    let m = b
        .document
        .plan_app(
            AppEdit::MoveView {
                instance_id: id_a,
                placement: ViewPlacement::BandBottom,
            },
            3,
        )
        .unwrap();
    assert_eq!(tab(&m.document).views[0].id, id_a);
    assert_eq!(tab(&m.document).views[0].display_name(), name);
    assert_eq!(
        tab(&m.document).views[0].placement,
        ViewPlacement::BandBottom
    );
    assert_eq!(tab(&m.document).panes, tab(&doc).panes);
    assert!(m.added.is_empty() && m.removed.is_empty());
    let r = m
        .document
        .plan_app(AppEdit::RemoveView { instance_id: id_a }, 4)
        .unwrap();
    assert_eq!(tab(&r.document).views.len(), 1);
    assert_eq!(tab(&r.document).views[0].id, id_b);
    assert_eq!(tab(&r.document).panes, tab(&doc).panes);
    assert!(
        r.document
            .plan_app(AppEdit::RemoveView { instance_id: id_a }, 5)
            .is_err()
    );
}
#[test]
fn closing_anchor_drops_pane_views_but_reanchors_same_tab_views_without_new_ids() {
    let (doc, _, tid, p1) = initial();
    let split = doc
        .plan(
            Edit::SplitPane {
                pane_id: p1,
                direction: Direction::Right,
                ratio: 0.5,
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            },
            1,
        )
        .unwrap();
    let p2 = split.added[0].id;
    let a = add_view(&split.document, tid, p1, ViewTarget::Tab);
    let tab_id = tab(&a.document).views[0].id;
    let b = add_view(&a.document, tid, p1, ViewTarget::Pane);
    let c = add_view(&b.document, tid, p2, ViewTarget::Pane);
    let other_id = tab(&c.document).views[2].id;
    let closed = c.document.plan(Edit::ClosePane { pane_id: p1 }, 5).unwrap();
    assert_eq!(closed.removed, vec![p1]);
    let views = &tab(&closed.document).views;
    assert_eq!(views.len(), 2);
    assert_eq!(views[0].id, tab_id);
    assert_eq!(views[0].pane_id, p2);
    assert_eq!(views[0].target, ViewTarget::Tab);
    assert_eq!(views[1].id, other_id);
    assert_eq!(views[1].pane_id, p2);
    assert_eq!(
        tab(&c.document).views[0].pane_id,
        p1,
        "input remains immutable"
    );
    let empty = closed
        .document
        .plan(Edit::ClosePane { pane_id: p2 }, 6)
        .unwrap();
    assert!(empty.document.snapshot().workspaces.is_empty());
}
#[test]
fn project_planning_is_explicit_nullable_and_rejects_invalid_paths_non_destructively() {
    let (doc, wid, _, _) = initial();
    let p = std::env::temp_dir().to_str().unwrap().to_owned();
    let set = doc
        .plan_app(
            AppEdit::SetProject {
                workspace_id: wid,
                project_dir: Some(p.clone()),
            },
            1,
        )
        .unwrap();
    assert_eq!(
        set.document.snapshot().workspaces[0].project_dir,
        Some(p.clone())
    );
    assert_eq!(set.document.snapshot().workspaces[0].cwd, "/tmp");
    let same = set
        .document
        .plan_app(
            AppEdit::SetProject {
                workspace_id: wid,
                project_dir: Some(p),
            },
            2,
        )
        .unwrap();
    assert!(matches!(
        same.outcome,
        EditOutcome::Updated { updated: false }
    ));
    let reset = set
        .document
        .plan_app(
            AppEdit::SetProject {
                workspace_id: wid,
                project_dir: None,
            },
            3,
        )
        .unwrap();
    assert_eq!(reset.document.snapshot().workspaces[0].project_dir, None);
    assert!(reset.added.is_empty() && reset.removed.is_empty());
    assert!(
        doc.plan_app(
            AppEdit::SetProject {
                workspace_id: wid,
                project_dir: Some("relative".into())
            },
            4
        )
        .is_err()
    );
    assert_eq!(doc.snapshot().workspaces[0].project_dir, None);
}
#[test]
fn invalid_or_cross_tab_targets_and_invalid_keys_do_not_modify_the_document() {
    let (doc, wid, tid, pid) = initial();
    let before = doc.to_json().unwrap();
    for edit in [
        AppEdit::Create {
            workspace_id: new_id().unwrap(),
            extension_key: "key".into(),
        },
        AppEdit::Create {
            workspace_id: wid,
            extension_key: String::new(),
        },
        AppEdit::AddView {
            tab_id: tid,
            pane_id: new_id().unwrap(),
            target: ViewTarget::Tab,
            extension_key: "key".into(),
            view_id: "good".into(),
            placement: ViewPlacement::Top,
        },
        AppEdit::AddView {
            tab_id: new_id().unwrap(),
            pane_id: pid,
            target: ViewTarget::Pane,
            extension_key: "key".into(),
            view_id: "good".into(),
            placement: ViewPlacement::Top,
        },
        AppEdit::RemoveView { instance_id: pid },
        AppEdit::MoveView {
            instance_id: pid,
            placement: ViewPlacement::Left,
        },
    ] {
        assert!(doc.plan_app(edit, 1).is_err());
        assert_eq!(doc.to_json().unwrap(), before);
    }
    let other = doc
        .plan(
            Edit::AddTab {
                workspace_id: wid,
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            },
            1,
        )
        .unwrap();
    assert!(
        other
            .document
            .plan_app(
                AppEdit::AddView {
                    tab_id: tid,
                    pane_id: other.added[0].id,
                    target: ViewTarget::Tab,
                    extension_key: "key".into(),
                    view_id: "good".into(),
                    placement: ViewPlacement::Left
                },
                2
            )
            .is_err()
    );
}
#[test]
fn pure_plan_enforces_limits_before_returning_effects() {
    let (mut doc, wid, tid, pid) = initial();
    for _ in 0..MAX_TAB_VIEWS {
        doc = add_view(&doc, tid, pid, ViewTarget::Tab).document;
    }
    let before = doc.to_json().unwrap();
    assert!(matches!(
        doc.plan_app(
            AppEdit::AddView {
                tab_id: tid,
                pane_id: pid,
                target: ViewTarget::Tab,
                extension_key: "key".into(),
                view_id: "good".into(),
                placement: ViewPlacement::Float
            },
            8
        ),
        Err(EditError::Limit)
    ));
    assert_eq!(doc.to_json().unwrap(), before);
    for _ in 1..MAX_PANES {
        doc = doc
            .plan_app(
                AppEdit::Create {
                    workspace_id: wid,
                    extension_key: "key".into(),
                },
                9,
            )
            .unwrap()
            .document;
    }
    let before = doc.to_json().unwrap();
    assert!(matches!(
        doc.plan_app(
            AppEdit::Create {
                workspace_id: wid,
                extension_key: "key".into()
            },
            10
        ),
        Err(EditError::Limit)
    ));
    assert_eq!(doc.to_json().unwrap(), before);
}
#[test]
fn ordinary_wire_edits_cannot_bypass_app_admission() {
    let (_, wid, tid, pid) = initial();
    for v in [
        serde_json::json!({"op":"create","workspace_id":wid,"extension_key":"key"}),
        serde_json::json!({"op":"create_app","workspace_id":wid,"extension_key":"key"}),
        serde_json::json!({"op":"add_view","tab_id":tid,"pane_id":pid,"target":"tab","extension_key":"key","view_id":"side","placement":"right"}),
        serde_json::json!({"op":"remove_view","instance_id":pid}),
        serde_json::json!({"op":"move_view","instance_id":pid,"placement":"left"}),
        serde_json::json!({"op":"set_project","workspace_id":wid,"project_dir":null}),
    ] {
        assert!(serde_json::from_value::<Edit>(v).is_err());
    }
}
