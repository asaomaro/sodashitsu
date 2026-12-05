use sodashitsu_domain::*;
use uuid::Uuid;
fn initial() -> (SessionDocument, Uuid, Uuid, Uuid) {
    let w = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let (wid, tid, pid) = (w.id, w.active_tab_id, w.tabs[0].focused_pane_id);
    let mut s = Snapshot::empty(0);
    s.workspaces.push(w);
    s.focus = Some(Focus {
        workspace_id: wid,
        tab_id: tid,
        pane_id: pid,
    });
    (SessionDocument::new(s).unwrap(), wid, tid, pid)
}
fn split(doc: &SessionDocument, pane_id: Uuid, direction: Direction) -> Change {
    doc.plan(
        Edit::SplitPane {
            pane_id,
            direction,
            ratio: 0.4,
            cwd: "/tmp".into(),
            shell: "/bin/sh".into(),
        },
        1,
    )
    .unwrap()
}
fn add(doc: &SessionDocument, workspace_id: Uuid) -> Change {
    doc.plan(
        Edit::AddTab {
            workspace_id,
            cwd: "/tmp".into(),
            shell: "/bin/sh".into(),
        },
        2,
    )
    .unwrap()
}
fn tab(doc: &SessionDocument) -> &Tab {
    &doc.snapshot().workspaces[0].tabs[0]
}
fn apply(doc: &SessionDocument, edit: Edit) -> SessionDocument {
    doc.plan(edit, 9).unwrap().document
}
#[test]
fn nested_close_preserves_sibling_identity_and_background_focus() {
    let (original, wid, tid, p1) = initial();
    let first = split(&original, p1, Direction::Right);
    let p2 = first.added[0].id;
    let outer = tab(&first.document).layout.clone();
    let second = split(&first.document, p2, Direction::Down);
    let p3 = second.added[0].id;
    assert_ne!(p1, p2);
    assert_ne!(p2, p3);
    assert_eq!(
        tab(&original).panes.len(),
        1,
        "planning cannot mutate source"
    );
    let background = add(&second.document, wid);
    let focus = background.document.snapshot().focus.clone();
    let result = background
        .document
        .plan(Edit::ClosePane { pane_id: p2 }, 4)
        .unwrap();
    assert_eq!(result.removed, vec![p2]);
    assert_eq!(
        result.document.snapshot().focus,
        focus,
        "background close must not steal focus"
    );
    match (&outer, &tab(&result.document).layout) {
        (
            Layout::Split {
                id: a,
                first: af,
                ratio: ar,
                ..
            },
            Layout::Split {
                id: b,
                first: bf,
                second,
                ratio: br,
                ..
            },
        ) => {
            assert_eq!((a, af, ar), (b, bf, br));
            assert_eq!(**second, Layout::Pane { pane_id: p3 });
        }
        _ => panic!("expected preserved outer split"),
    }
    let focused = apply(&result.document, Edit::FocusPane { pane_id: p3 });
    let closed = apply(&focused, Edit::ClosePane { pane_id: p3 });
    assert_eq!(tab(&closed).layout, Layout::Pane { pane_id: p1 });
    assert_eq!(
        closed.snapshot().focus,
        Some(Focus {
            workspace_id: wid,
            tab_id: tid,
            pane_id: p1
        })
    );
    assert!(SessionDocument::parse(&closed.to_json().unwrap()).is_ok());
}
#[test]
fn cascade_closes_exact_process_set_without_recreating_workspace() {
    let (doc, wid, _, p1) = initial();
    let c = split(&doc, p1, Direction::Right);
    let p2 = c.added[0].id;
    let a = add(&c.document, wid);
    let new_tab = a.document.snapshot().workspaces[0].active_tab_id;
    let final_pane = a.added[0].id;
    let closed = a
        .document
        .plan(
            Edit::CloseTab {
                tab_id: tab(&doc).id,
                expected_pane_ids: None,
            },
            5,
        )
        .unwrap();
    assert_eq!(closed.removed, vec![p1, p2]);
    assert_eq!(
        closed.document.snapshot().workspaces[0].active_tab_id,
        new_tab
    );
    assert_eq!(
        closed.document.snapshot().focus.as_ref().unwrap().pane_id,
        final_pane
    );
    let final_close = closed
        .document
        .plan(
            Edit::ClosePane {
                pane_id: final_pane,
            },
            6,
        )
        .unwrap();
    assert!(final_close.document.snapshot().workspaces.is_empty());
    assert!(final_close.document.snapshot().focus.is_none());
    assert_eq!(final_close.removed, vec![final_pane]);
}
#[test]
fn focus_zoom_names_ratio_and_relative_order_are_current_intents() {
    let (doc, wid, t1, p1) = initial();
    let c = split(&doc, p1, Direction::Down);
    let p2 = c.added[0].id;
    let split_id = match tab(&c.document).layout {
        Layout::Split { id, .. } => id,
        _ => unreachable!(),
    };
    let zoom = apply(
        &c.document,
        Edit::ZoomPane {
            pane_id: p1,
            enabled: true,
        },
    );
    assert_eq!(tab(&zoom).zoomed_pane_id, Some(p1));
    let no_op = apply(
        &zoom,
        Edit::ZoomPane {
            pane_id: p2,
            enabled: false,
        },
    );
    assert_eq!(tab(&no_op).zoomed_pane_id, Some(p1));
    let focus = apply(&no_op, Edit::FocusPane { pane_id: p2 });
    assert_eq!(tab(&focus).zoomed_pane_id, None);
    let named = apply(
        &focus,
        Edit::RenamePane {
            pane_id: p2,
            label: Some("作業😀".into()),
        },
    );
    assert_eq!(tab(&named).panes[1].label.as_deref(), Some("作業😀"));
    let named = apply(
        &named,
        Edit::RenameTab {
            tab_id: t1,
            label: "端末".into(),
        },
    );
    assert_eq!(tab(&named).label, "端末");
    let resized = apply(
        &named,
        Edit::ResizeSplit {
            split_id,
            ratio: 0.7,
        },
    );
    assert!(matches!(
        tab(&resized).layout,
        Layout::Split { ratio: 0.7, .. }
    ));
    let a = add(&resized, wid);
    let t2 = a.document.snapshot().workspaces[0].active_tab_id;
    let b = add(&a.document, wid);
    let t3 = b.document.snapshot().workspaces[0].active_tab_id;
    let moved = apply(
        &b.document,
        Edit::MoveTab {
            tab_id: t3,
            before_id: Some(t1),
        },
    );
    assert_eq!(
        moved.snapshot().workspaces[0]
            .tabs
            .iter()
            .map(|t| t.id)
            .collect::<Vec<_>>(),
        vec![t3, t1, t2]
    );
    assert_eq!(moved.snapshot().focus, b.document.snapshot().focus);
    let moved = apply(
        &moved,
        Edit::MoveTab {
            tab_id: t3,
            before_id: None,
        },
    );
    assert_eq!(
        moved.snapshot().workspaces[0]
            .tabs
            .iter()
            .map(|t| t.id)
            .collect::<Vec<_>>(),
        vec![t1, t2, t3]
    );
}
#[test]
fn invalid_edits_never_change_source_or_bypass_domain_budgets() {
    let (doc, _, tab_id, pane_id) = initial();
    let bytes = doc.to_json().unwrap();
    for ratio in [0.0, 1.0, -0.1, f64::NAN, f64::INFINITY] {
        assert!(matches!(
            doc.plan(
                Edit::SplitPane {
                    pane_id,
                    direction: Direction::Right,
                    ratio,
                    cwd: "/tmp".into(),
                    shell: "/bin/sh".into()
                },
                1
            ),
            Err(EditError::InvalidInput)
        ));
    }
    assert!(matches!(
        doc.plan(
            Edit::RenameTab {
                tab_id,
                label: "\0".into()
            },
            0
        ),
        Err(EditError::InvalidInput)
    ));
    assert!(matches!(
        doc.plan(
            Edit::RenamePane {
                pane_id,
                label: Some("a".repeat(MAX_TEXT_BYTES + 1))
            },
            0
        ),
        Err(EditError::Limit)
    ));
    assert!(matches!(
        doc.plan(
            Edit::MoveTab {
                tab_id,
                before_id: Some(tab_id)
            },
            0
        ),
        Err(EditError::InvalidInput)
    ));
    assert!(matches!(
        doc.plan(
            Edit::MoveTab {
                tab_id,
                before_id: Some(new_id().unwrap())
            },
            0
        ),
        Err(EditError::NotFound)
    ));
    assert!(matches!(
        doc.plan(
            Edit::ClosePane {
                pane_id: Uuid::nil()
            },
            0
        ),
        Err(EditError::NotFound)
    ));
    let mut nested = doc.clone();
    for _ in 1..MAX_LAYOUT_DEPTH {
        nested = split(&nested, pane_id, Direction::Right).document;
    }
    assert!(matches!(
        nested.plan(
            Edit::SplitPane {
                pane_id,
                direction: Direction::Down,
                ratio: 0.5,
                cwd: "/tmp".into(),
                shell: "/bin/sh".into()
            },
            1
        ),
        Err(EditError::Limit)
    ));
    assert_eq!(doc.to_json().unwrap(), bytes);
}
#[test]
fn wire_requires_exact_fields_and_canonical_identifiers() {
    let p = new_id().unwrap().to_string();
    let valid = serde_json::json!({"op":"move_tab","tab_id":p,"before_id":null});
    assert!(serde_json::from_value::<Edit>(valid.clone()).is_ok());
    for text in [
        p.to_uppercase(),
        p.replace('-', ""),
        Uuid::nil().to_string(),
    ] {
        let mut bad = valid.clone();
        bad["tab_id"] = text.into();
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for key in ["before_id", "tab_id", "op"] {
        let mut bad = valid.clone();
        bad.as_object_mut().unwrap().remove(key);
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let mut extra = valid;
    extra["unknown"] = true.into();
    assert!(serde_json::from_value::<Edit>(extra).is_err());
    assert!(
        serde_json::from_value::<Edit>(serde_json::json!({"op":"rename_pane","pane_id":p}))
            .is_err()
    );
    assert!(
        serde_json::from_value::<Edit>(
            serde_json::json!({"op":"rename_pane","pane_id":p,"label":null})
        )
        .is_ok()
    );
}

#[test]
fn conditional_close_requires_the_exact_confirmed_set_before_deletion() {
    let (doc, _, tab_id, p1) = initial();
    let changed = split(&doc, p1, Direction::Right);
    let p2 = changed.added[0].id;
    let before = changed.document.to_json().unwrap();
    for expected in [
        vec![p1],
        vec![p2],
        vec![],
        vec![p1, p2, new_id().unwrap()],
        vec![p1, new_id().unwrap()],
    ] {
        assert!(matches!(
            changed.document.plan(
                Edit::CloseTab {
                    tab_id,
                    expected_pane_ids: Some(expected)
                },
                4
            ),
            Err(EditError::Conflict)
        ));
    }
    for expected in [vec![p1, p1], vec![Uuid::nil()]] {
        assert!(matches!(
            changed.document.plan(
                Edit::CloseTab {
                    tab_id,
                    expected_pane_ids: Some(expected)
                },
                4
            ),
            Err(EditError::InvalidInput)
        ));
    }
    assert_eq!(changed.document.to_json().unwrap(), before);
    let closed = changed
        .document
        .plan(
            Edit::CloseTab {
                tab_id,
                expected_pane_ids: Some(vec![p2, p1]),
            },
            4,
        )
        .unwrap();
    assert_eq!(closed.removed, vec![p1, p2]);
    assert!(closed.document.snapshot().workspaces.is_empty());
}
#[test]
fn close_wire_requires_explicit_nullable_expectation_and_strict_ids() {
    let (_, _, tab_id, pane_id) = initial();
    let value = serde_json::json!({"op":"close_tab","tab_id":tab_id,"expected_pane_ids":[pane_id]});
    assert!(serde_json::from_value::<Edit>(value.clone()).is_ok());
    let mut missing = value.clone();
    missing.as_object_mut().unwrap().remove("expected_pane_ids");
    assert!(serde_json::from_value::<Edit>(missing).is_err());
    for bad in [
        serde_json::json!(["p-1"]),
        serde_json::json!([pane_id.to_string().replace('-', "")]),
        serde_json::json!([Uuid::nil()]),
        serde_json::json!(true),
    ] {
        let mut invalid = value.clone();
        invalid["expected_pane_ids"] = bad;
        assert!(serde_json::from_value::<Edit>(invalid).is_err());
    }
    let mut global = value;
    global["expected_pane_ids"] = serde_json::Value::Null;
    assert!(serde_json::from_value::<Edit>(global).is_ok());
}

#[test]
fn workspace_add_rename_and_close_preserve_other_identity() {
    let (original, wid, tid, pid) = initial();
    let created = original
        .plan(
            Edit::AddWorkspace {
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            },
            1,
        )
        .unwrap();
    let (new_wid, new_tid, new_pid) = match created.outcome {
        EditOutcome::Workspace {
            workspace_id,
            tab_id,
            pane_id,
        } => (workspace_id, tab_id, pane_id),
        _ => panic!("workspace outcome"),
    };
    assert_ne!(new_wid, wid);
    assert_eq!(created.added[0].id, new_pid);
    assert_eq!(
        created
            .document
            .snapshot()
            .focus
            .as_ref()
            .unwrap()
            .workspace_id,
        new_wid
    );
    let renamed = apply(
        &created.document,
        Edit::RenameWorkspace {
            workspace_id: new_wid,
            label: "作業".into(),
        },
    );
    assert_eq!(renamed.snapshot().workspaces[1].label, "作業");
    let extra = add(&renamed, new_wid);
    let extra_pid = extra.added[0].id;
    let split = split(&extra.document, extra_pid, Direction::Right);
    let split_pid = split.added[0].id;
    let focused = apply(&split.document, Edit::FocusPane { pane_id: pid });
    let closed = focused
        .plan(
            Edit::CloseWorkspace {
                workspace_id: new_wid,
            },
            5,
        )
        .unwrap();
    let removed: std::collections::BTreeSet<_> = closed.removed.into_iter().collect();
    assert_eq!(
        removed,
        [new_pid, extra_pid, split_pid].into_iter().collect()
    );
    assert_eq!(closed.document.snapshot().workspaces.len(), 1);
    assert_eq!(closed.document.snapshot().workspaces[0].tabs[0].id, tid);
    assert_eq!(
        closed.document.snapshot().focus.as_ref().unwrap().pane_id,
        pid
    );
    let last = closed
        .document
        .plan(Edit::CloseWorkspace { workspace_id: wid }, 6)
        .unwrap();
    assert!(last.document.snapshot().workspaces.is_empty());
    assert!(last.document.snapshot().focus.is_none());
    assert_eq!(last.removed, vec![pid]);
    assert_ne!(new_tid, tid);
}

#[test]
fn arrangement_preserves_leaves_and_reserves_distinct_split_ids() {
    let (doc, _, _, a) = initial();
    let one = split(&doc, a, Direction::Right);
    let b = one.added[0].id;
    let two = split(&one.document, b, Direction::Down);
    let c = two.added[0].id;
    let before = two.document;
    let (parent, axis, ratio) = nearest_parent_split(&tab(&before).layout, c).unwrap();
    assert_eq!((axis, ratio), (Direction::Down, 0.4));
    let swapped = before
        .plan(
            Edit::SwapPanes {
                source: a,
                target: c,
            },
            10,
        )
        .unwrap();
    assert!(swapped.added.is_empty() && swapped.removed.is_empty());
    assert_eq!(
        nearest_parent_split(&tab(&swapped.document).layout, a)
            .unwrap()
            .0,
        parent
    );
    assert_eq!(tab(&swapped.document).panes, tab(&before).panes);
    let Layout::Split { id: root_id, .. } = &tab(&before).layout else {
        panic!("root split")
    };
    assert_eq!(
        tab(&swapped.document).layout,
        Layout::Split {
            id: *root_id,
            direction: Direction::Right,
            ratio: 0.4,
            first: Box::new(Layout::Pane { pane_id: c }),
            second: Box::new(Layout::Split {
                id: parent,
                direction: Direction::Down,
                ratio: 0.4,
                first: Box::new(Layout::Pane { pane_id: b }),
                second: Box::new(Layout::Pane { pane_id: a }),
            }),
        }
    );
    for edge in [Edge::Left, Edge::Right, Edge::Up, Edge::Down] {
        let id = new_id().unwrap();
        let moved = before
            .plan(
                Edit::MovePaneToEdge {
                    source: a,
                    target: c,
                    split_id: id,
                    edge,
                },
                10,
            )
            .unwrap();
        assert!(moved.added.is_empty() && moved.removed.is_empty());
        assert_eq!(tab(&moved.document).panes, tab(&before).panes);
        assert_eq!(
            nearest_parent_split(&tab(&moved.document).layout, a)
                .unwrap()
                .0,
            id
        );
        fn find_split(node: &Layout, wanted: Uuid) -> Option<&Layout> {
            match node {
                Layout::Split { id, .. } if *id == wanted => Some(node),
                Layout::Split { first, second, .. } => {
                    find_split(first, wanted).or_else(|| find_split(second, wanted))
                }
                _ => None,
            }
        }
        let Layout::Split {
            direction,
            ratio,
            first,
            second,
            ..
        } = find_split(&tab(&moved.document).layout, id).unwrap()
        else {
            unreachable!()
        };
        assert_eq!(
            *direction,
            if matches!(edge, Edge::Left | Edge::Right) {
                Direction::Right
            } else {
                Direction::Down
            }
        );
        assert_eq!(*ratio, 0.5);
        let (left, right) = if matches!(edge, Edge::Left | Edge::Up) {
            (a, c)
        } else {
            (c, a)
        };
        assert_eq!(**first, Layout::Pane { pane_id: left });
        assert_eq!(**second, Layout::Pane { pane_id: right });
        assert_eq!(
            nearest_parent_split(&tab(&moved.document).layout, b)
                .unwrap()
                .0,
            parent
        );
        let Layout::Split { first, .. } = &tab(&moved.document).layout else {
            panic!("outer sibling remains")
        };
        assert_eq!(**first, Layout::Pane { pane_id: b });
        assert!(
            before
                .plan(
                    Edit::MovePaneToEdge {
                        source: a,
                        target: c,
                        split_id: parent,
                        edge
                    },
                    10
                )
                .is_err()
        );
        assert!(
            before
                .plan(
                    Edit::MovePaneToEdge {
                        source: a,
                        target: c,
                        split_id: a,
                        edge
                    },
                    10
                )
                .is_err()
        );
    }
    let replaced = before
        .plan(
            Edit::ReplacePane {
                source: a,
                target: c,
            },
            10,
        )
        .unwrap();
    assert_eq!(replaced.removed, vec![c]);
    assert_eq!(
        tab(&replaced.document)
            .panes
            .iter()
            .map(|p| p.id)
            .collect::<Vec<_>>(),
        vec![a, b]
    );
    assert_eq!(tab(&replaced.document).focused_pane_id, a);
    for value in [
        serde_json::json!({"op":"swap_panes","source":a,"target":b}),
        serde_json::json!({"op":"move_pane_to_edge","source":a,"target":b,"split_id":new_id().unwrap(),"edge":"left"}),
        serde_json::json!({"op":"replace_pane","source":a,"target":b}),
    ] {
        assert!(serde_json::from_value::<Edit>(value).is_err());
    }
}

#[test]
fn transfer_preserves_panes_and_cleans_empty_source() {
    let (original, wid, old_tab, pane) = initial();
    let new_tab = sodashitsu_domain::new_id().unwrap();
    let change = original
        .plan(
            Edit::MoveTerminalPane {
                source: pane,
                workspace_id: wid,
                tab_id: None,
                reserved_id: new_tab,
            },
            1,
        )
        .unwrap();
    assert!(change.added.is_empty() && change.removed.is_empty());
    let s = change.document.snapshot();
    assert_eq!(s.workspaces.len(), 1);
    assert_eq!(s.workspaces[0].tabs.len(), 1);
    assert_ne!(old_tab, new_tab);
    assert_eq!(s.workspaces[0].tabs[0].id, new_tab);
    assert_eq!(s.workspaces[0].tabs[0].panes[0].id, pane);
    assert_eq!(s.focus.as_ref().unwrap().pane_id, pane);
}

#[test]
fn transfer_inserts_right_and_preserves_remaining_layout() {
    let (original, wid, old_tab, pane) = initial();
    let split = split(&original, pane, Direction::Down);
    let remaining = split.added[0].id;
    let added = add(&split.document, wid);
    let dest = added.document.snapshot().workspaces[0].active_tab_id;
    let anchor = added.added[0].id;
    let split_id = sodashitsu_domain::new_id().unwrap();
    let change = added
        .document
        .plan(
            Edit::MoveTerminalPane {
                source: pane,
                workspace_id: wid,
                tab_id: Some(dest),
                reserved_id: split_id,
            },
            3,
        )
        .unwrap();
    assert!(change.added.is_empty() && change.removed.is_empty());
    let w = &change.document.snapshot().workspaces[0];
    let old = w.tabs.iter().find(|t| t.id == old_tab).unwrap();
    assert_eq!(old.layout, Layout::Pane { pane_id: remaining });
    let target = w.tabs.iter().find(|t| t.id == dest).unwrap();
    assert_eq!(
        target.layout,
        Layout::Split {
            id: split_id,
            direction: Direction::Right,
            ratio: 0.5,
            first: Box::new(Layout::Pane { pane_id: anchor }),
            second: Box::new(Layout::Pane { pane_id: pane })
        }
    );
    assert!(
        original
            .plan(
                Edit::MoveTerminalPane {
                    source: pane,
                    workspace_id: wid,
                    tab_id: None,
                    reserved_id: pane
                },
                3
            )
            .is_err()
    );
    assert!(serde_json::from_str::<Edit>(&format!(r#"{{"op":"move_terminal_pane","source":"{pane}","workspace_id":"{wid}","tab_id":null,"reserved_id":"{split_id}"}}"#)).is_err());
}

#[test]
fn workspace_organization_preserves_structure_and_orders_members() {
    let (doc, first, _, _) = initial();
    let second = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let third = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    let (second_id, third_id) = (second.id, third.id);
    let mut snapshot = doc.snapshot().clone();
    snapshot.workspaces.extend([second, third]);
    let doc = SessionDocument::new(snapshot).unwrap();
    let original = doc.snapshot().clone();
    let group = new_id().unwrap();
    let organize =
        |doc: &SessionDocument, op| doc.plan(Edit::WorkspaceOrganization(op), 42).unwrap();
    let doc = organize(
        &doc,
        OrganizationEdit::CreateGroup {
            group_id: group,
            label: "組".into(),
        },
    )
    .document;
    let destination = || {
        Some(OrganizationDestination {
            group_id: group,
            expected_label: "組".into(),
        })
    };
    let doc = organize(
        &doc,
        OrganizationEdit::SetMembership {
            workspace_id: first,
            expected_group_id: None,
            destination: destination(),
        },
    )
    .document;
    let doc = organize(
        &doc,
        OrganizationEdit::SetMembership {
            workspace_id: second_id,
            expected_group_id: None,
            destination: destination(),
        },
    )
    .document;
    let change = organize(
        &doc,
        OrganizationEdit::MoveWorkspace {
            workspace_id: second_id,
            expected_group_id: Some(group),
            direction: OrganizationDirection::Previous,
            expected_neighbor_id: Some(first),
        },
    );
    assert!(change.added.is_empty() && change.removed.is_empty());
    let doc = change.document;
    assert_eq!(doc.snapshot().focus, original.focus);
    for old in &original.workspaces {
        let new = doc
            .snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == old.id)
            .unwrap();
        assert_eq!(new.tabs, old.tabs);
        assert_eq!(new.active_tab_id, old.active_tab_id);
    }
    assert!(
        doc.plan(
            Edit::WorkspaceOrganization(OrganizationEdit::DeleteGroup {
                group_id: group,
                expected_label: "組".into(),
                expected_member_ids: vec![first, second_id]
            }),
            1
        )
        .is_err()
    );
    let change = organize(
        &doc,
        OrganizationEdit::DeleteGroup {
            group_id: group,
            expected_label: "組".into(),
            expected_member_ids: vec![second_id, first],
        },
    );
    assert_eq!(
        change
            .document
            .snapshot()
            .workspaces
            .iter()
            .map(|w| w.id)
            .collect::<Vec<_>>(),
        vec![third_id, second_id, first]
    );
    assert!(change.document.snapshot().groups.is_empty());
    let edge = organize(
        &change.document,
        OrganizationEdit::MoveWorkspace {
            workspace_id: third_id,
            expected_group_id: None,
            direction: OrganizationDirection::Previous,
            expected_neighbor_id: None,
        },
    );
    assert!(matches!(
        edge.outcome,
        EditOutcome::Updated { updated: false }
    ));
    assert!(
        change
            .document
            .plan(
                Edit::WorkspaceOrganization(OrganizationEdit::MoveWorkspace {
                    workspace_id: third_id,
                    expected_group_id: None,
                    direction: OrganizationDirection::Next,
                    expected_neighbor_id: None
                }),
                1
            )
            .is_err()
    );
    assert!(
        doc.plan(
            Edit::WorkspaceOrganization(OrganizationEdit::CreateGroup {
                group_id: first,
                label: "duplicate".into()
            }),
            1
        )
        .is_err()
    );
}

#[test]
fn workspace_organization_not_decoded_by_generic_edit() {
    let value = serde_json::json!({"op":"workspace_organization", "group_id":new_id().unwrap(), "label":"x"});
    assert!(serde_json::from_value::<Edit>(value).is_err());
    let value =
        serde_json::json!({"op":"rename_workspace", "workspace_id":new_id().unwrap(), "label":"x"});
    assert!(serde_json::from_value::<Edit>(value).is_ok());
}

#[test]
fn workspace_organization_rejects_non_rfc_v4() {
    let (doc, _, _, _) = initial();
    let group_id = Uuid::parse_str("00000000-0000-4000-0000-000000000001").unwrap();
    assert!(matches!(
        doc.plan(
            Edit::WorkspaceOrganization(OrganizationEdit::CreateGroup {
                group_id,
                label: "invalid variant".into(),
            }),
            1,
        ),
        Err(EditError::InvalidInput)
    ));
}

#[test]
fn ungrouped_position_survives_current_document_and_organization_edits() {
    let (doc, _, _, _) = initial();
    let a = new_id().unwrap();
    let b = Uuid::parse_str("bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb").unwrap();
    let c = new_id().unwrap();
    let edit = |doc: &SessionDocument, op| {
        doc.plan(Edit::WorkspaceOrganization(op), 42)
            .unwrap()
            .document
    };
    let doc = edit(
        &doc,
        OrganizationEdit::CreateGroup {
            group_id: a,
            label: "a".into(),
        },
    );
    let mut doc = edit(
        &doc,
        OrganizationEdit::CreateGroup {
            group_id: b,
            label: "b".into(),
        },
    );
    doc.set_ungrouped_before_group_id(Some(b)).unwrap();
    for invalid in [
        b.to_string().to_uppercase(),
        format!("{{{b}}}"),
        format!("urn:uuid:{b}"),
    ] {
        let mut public: serde_json::Value =
            serde_json::from_slice(&doc.to_json().unwrap()).unwrap();
        public["ungrouped_before_group_id"] = serde_json::Value::String(invalid.clone());
        assert!(SessionDocument::parse(&serde_json::to_vec(&public).unwrap()).is_err());
        let mut stored: serde_json::Value =
            serde_json::from_slice(&doc.to_storage_json().unwrap()).unwrap();
        stored["ungrouped_before_group_id"] = serde_json::Value::String(invalid);
        assert!(SessionDocument::parse_storage(&serde_json::to_vec(&stored).unwrap()).is_err());
    }
    assert!(
        doc.set_ungrouped_before_group_id(Some(new_id().unwrap()))
            .is_err()
    );
    assert_eq!(
        SessionDocument::parse(&doc.to_json().unwrap()).unwrap(),
        doc
    );
    assert_eq!(
        SessionDocument::parse_storage(&doc.to_storage_json().unwrap()).unwrap(),
        doc
    );
    let mut invalid: serde_json::Value = serde_json::from_slice(&doc.to_json().unwrap()).unwrap();
    invalid["ungrouped_before_group_id"] = serde_json::json!(new_id().unwrap());
    assert!(SessionDocument::parse(&serde_json::to_vec(&invalid).unwrap()).is_err());
    let doc = edit(
        &doc,
        OrganizationEdit::CreateGroup {
            group_id: c,
            label: "c".into(),
        },
    );
    assert_eq!(
        doc.snapshot()
            .groups
            .iter()
            .map(|g| g.id)
            .collect::<Vec<_>>(),
        vec![a, c, b]
    );
    let doc = edit(
        &doc,
        OrganizationEdit::MoveGroup {
            group_id: b,
            direction: OrganizationDirection::Previous,
            expected_neighbor_id: Some(c),
        },
    );
    assert_eq!(doc.ungrouped_before_group_id(), Some(c));
    let doc = edit(
        &doc,
        OrganizationEdit::DeleteGroup {
            group_id: c,
            expected_label: "c".into(),
            expected_member_ids: vec![],
        },
    );
    assert_eq!(doc.ungrouped_before_group_id(), None);
    assert_eq!(
        SessionDocument::parse_storage(&doc.to_storage_json().unwrap()).unwrap(),
        doc
    );
}

#[test]
fn organization_item_membership_and_order_are_atomic() {
    let (doc, a, _, _) = initial();
    let b = Workspace::single("/tmp/b".into(), "/bin/sh".into()).unwrap();
    let c = Workspace::single("/tmp/c".into(), "/bin/sh".into()).unwrap();
    let (bid, cid) = (b.id, c.id);
    let mut s = doc.snapshot().clone();
    s.workspaces.extend([b, c]);
    let doc = SessionDocument::new(s).unwrap();
    let projection = OrganizationProjection {
        items: vec![
            OrganizationProjectedItem {
                workspace_id: a,
                members: vec![a, bid],
            },
            OrganizationProjectedItem {
                workspace_id: cid,
                members: vec![cid],
            },
        ],
        containers: vec![OrganizationContainer {
            group_id: None,
            items: vec![a, cid],
        }],
    };
    let group = new_id().unwrap();
    let change = doc
        .plan(
            Edit::WorkspaceOrganization(OrganizationEdit::CreateGroupForItem {
                group_id: group,
                label: "work".into(),
                workspace_id: bid,
                projection: projection.clone(),
            }),
            42,
        )
        .unwrap();
    assert!(change.added.is_empty() && change.removed.is_empty());
    let created = change.document;
    assert_eq!(created.snapshot().focus, doc.snapshot().focus);
    assert_eq!(
        created
            .snapshot()
            .workspaces
            .iter()
            .filter(|w| w.group_id == Some(group))
            .map(|w| w.id)
            .collect::<Vec<_>>(),
        vec![a, bid]
    );
    assert_eq!(
        SessionDocument::parse_storage(&created.to_storage_json().unwrap()).unwrap(),
        created
    );
    let split_projection = OrganizationProjection {
        items: projection.items.clone(),
        containers: vec![
            OrganizationContainer {
                group_id: Some(group),
                items: vec![a],
            },
            OrganizationContainer {
                group_id: None,
                items: vec![cid],
            },
        ],
    };
    assert!(
        created
            .plan(
                Edit::WorkspaceOrganization(OrganizationEdit::MoveItemBefore {
                    item: OrganizationItem::Workspace(a),
                    before: Some(OrganizationItem::Workspace(cid)),
                    projection: split_projection.clone(),
                }),
                43
            )
            .is_err()
    );
    let moved = created
        .plan(
            Edit::WorkspaceOrganization(OrganizationEdit::SetItemMembership {
                workspace_id: bid,
                destination: None,
                projection: split_projection,
            }),
            44,
        )
        .unwrap()
        .document;
    assert_eq!(
        moved
            .snapshot()
            .workspaces
            .iter()
            .filter(|w| w.group_id.is_none())
            .map(|w| w.id)
            .collect::<Vec<_>>(),
        vec![cid, a, bid]
    );
    let projection = OrganizationProjection {
        items: projection.items,
        containers: vec![OrganizationContainer {
            group_id: None,
            items: vec![cid, a],
        }],
    };
    let unchanged = moved
        .plan(
            Edit::WorkspaceOrganization(OrganizationEdit::MoveItemBefore {
                item: OrganizationItem::Workspace(cid),
                before: Some(OrganizationItem::Workspace(a)),
                projection: projection.clone(),
            }),
            45,
        )
        .unwrap();
    assert!(matches!(
        unchanged.outcome,
        EditOutcome::Updated { updated: false }
    ));
    let reordered = moved
        .plan(
            Edit::WorkspaceOrganization(OrganizationEdit::MoveItemBefore {
                item: OrganizationItem::Workspace(bid),
                before: Some(OrganizationItem::Workspace(cid)),
                projection: projection.clone(),
            }),
            45,
        )
        .unwrap();
    assert_eq!(
        reordered
            .document
            .snapshot()
            .workspaces
            .iter()
            .map(|w| w.id)
            .collect::<Vec<_>>(),
        vec![a, bid, cid]
    );
    assert!(
        moved
            .plan(
                Edit::WorkspaceOrganization(OrganizationEdit::MoveItemBefore {
                    item: OrganizationItem::Workspace(a),
                    before: Some(OrganizationItem::Workspace(bid)),
                    projection,
                }),
                45
            )
            .is_err()
    );
}

#[test]
fn close_workspaces_is_one_validated_change_and_preserves_other_focus() {
    let (first, first_id, _, first_pane) = initial();
    let second = first
        .plan(
            Edit::AddWorkspace {
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            },
            1,
        )
        .unwrap();
    let second_id = second.document.snapshot().workspaces[1].id;
    let second_pane = second.document.snapshot().workspaces[1].tabs[0].panes[0].id;
    let third = second
        .document
        .plan(
            Edit::AddWorkspace {
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            },
            2,
        )
        .unwrap();
    let third_id = third.document.snapshot().workspaces[2].id;
    let before = third.document.to_json().unwrap();
    let focus = third.document.snapshot().focus.clone();
    for invalid in [
        vec![],
        vec![first_id, first_id],
        vec![first_id, new_id().unwrap()],
    ] {
        assert!(
            third
                .document
                .plan(
                    Edit::CloseWorkspaces {
                        workspace_ids: invalid
                    },
                    3
                )
                .is_err()
        );
        assert_eq!(third.document.to_json().unwrap(), before);
    }
    let closed = third
        .document
        .plan(
            Edit::CloseWorkspaces {
                workspace_ids: vec![second_id, first_id],
            },
            3,
        )
        .unwrap();
    assert!(closed.added.is_empty());
    assert_eq!(closed.removed, vec![first_pane, second_pane]);
    assert_eq!(closed.document.snapshot().workspaces.len(), 1);
    assert_eq!(closed.document.snapshot().workspaces[0].id, third_id);
    assert_eq!(closed.document.snapshot().focus, focus);
    let last = closed
        .document
        .plan(
            Edit::CloseWorkspaces {
                workspace_ids: vec![third_id],
            },
            4,
        )
        .unwrap();
    assert!(last.document.snapshot().workspaces.is_empty());
    assert!(last.document.snapshot().focus.is_none());
    assert!(
        serde_json::from_value::<Edit>(
            serde_json::json!({"op":"close_workspaces","workspace_ids":[first_id]})
        )
        .is_err()
    );
}

#[test]
fn command_pane_close_restores_zoom_without_stealing_background_focus() {
    let (original, workspace, _, origin) = initial();
    let opened = original
        .plan(
            Edit::SplitCommandPane {
                pane_id: origin,
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            },
            1,
        )
        .unwrap();
    let command = opened.added[0].id;
    assert_eq!(tab(&opened.document).zoomed_pane_id, Some(command));
    let background = add(&opened.document, workspace).document;
    let focus = background.snapshot().focus.clone();
    let closed = background
        .plan(
            Edit::CloseCommandPane {
                pane_id: command,
                origin,
                previous_zoom: None,
            },
            2,
        )
        .unwrap();
    assert_eq!(closed.removed, vec![command]);
    assert_eq!(closed.document.snapshot().focus, focus);
    assert_eq!(tab(&closed.document).zoomed_pane_id, None);
    assert_eq!(tab(&closed.document).focused_pane_id, origin);
}
