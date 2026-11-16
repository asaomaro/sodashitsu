use serde_json::{Value, json};
use sodashitsu_domain::*;
use uuid::Uuid;
fn sample() -> Snapshot {
    let mut w = Workspace::single("/tmp/native-操舵室".into(), "/bin/sh".into()).unwrap();
    w.label = "作業場所😀".into();
    let pane = Pane {
        id: new_id().unwrap(),
        label: Some("端末".into()),
        content: PaneContent::Terminal {
            cwd: w.cwd.clone(),
            shell: "/bin/sh".into(),
        },
    };
    let tab = &mut w.tabs[0];
    tab.layout = Layout::Split {
        id: new_id().unwrap(),
        direction: Direction::Down,
        ratio: 0.5544344855730212,
        first: Box::new(tab.layout.clone()),
        second: Box::new(Layout::Pane { pane_id: pane.id }),
    };
    tab.focused_pane_id = pane.id;
    tab.zoomed_pane_id = Some(pane.id);
    tab.panes.push(pane);
    let focus = Focus {
        workspace_id: w.id,
        tab_id: w.active_tab_id,
        pane_id: tab.focused_pane_id,
    };
    let group = Group {
        id: new_id().unwrap(),
        label: "group".into(),
        collapsed: true,
    };
    w.group_id = Some(group.id);
    Snapshot {
        saved_ms: u64::MAX,
        workspaces: vec![w],
        groups: vec![group],
        focus: Some(focus),
    }
}
fn value(s: Snapshot) -> Value {
    serde_json::from_slice(&SessionDocument::new(s).unwrap().to_json().unwrap()).unwrap()
}
fn parse(v: &Value) -> Result<SessionDocument> {
    SessionDocument::parse(&serde_json::to_vec(v).unwrap())
}
#[test]
fn native_creation_uuid_and_roundtrip_preserve_state() {
    let snapshot = sample();
    let doc = SessionDocument::new(snapshot.clone()).unwrap();
    let bytes = doc.to_json().unwrap();
    let restored = SessionDocument::parse(&bytes).unwrap();
    assert_eq!(restored.snapshot(), &snapshot);
    assert_eq!(restored.into_snapshot(), snapshot);
    let empty = SessionDocument::empty(0);
    assert_eq!(
        SessionDocument::parse(&empty.to_json().unwrap()).unwrap(),
        empty
    );
    let a = new_id().unwrap();
    let b = new_id().unwrap();
    assert_ne!(a, b);
    assert_eq!(a.get_version_num(), 4);
    assert_eq!(
        Workspace::single("".into(), "sh".into()),
        Err(Error::InvalidSession)
    );
    assert_eq!(
        Workspace::single("/tmp".into(), "".into()),
        Err(Error::InvalidSession)
    );
}
#[test]
fn required_fields_unknown_fields_and_types_are_rejected() {
    let base = value(sample());
    for pointer in [
        "",
        "/snapshot",
        "/snapshot/groups/0",
        "/snapshot/focus",
        "/snapshot/workspaces/0",
        "/snapshot/workspaces/0/tabs/0",
        "/snapshot/workspaces/0/tabs/0/panes/0",
        "/snapshot/workspaces/0/tabs/0/panes/0/content",
        "/snapshot/workspaces/0/tabs/0/layout",
        "/snapshot/workspaces/0/tabs/0/layout/first",
    ] {
        let mut v = base.clone();
        v.pointer_mut(pointer)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert("unexpected".into(), json!(true));
        assert!(parse(&v).is_err(), "unknown {pointer}");
        let keys: Vec<_> = base
            .pointer(pointer)
            .unwrap()
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        for key in keys {
            let mut v = base.clone();
            v.pointer_mut(pointer)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove(&key);
            assert!(parse(&v).is_err(), "missing {pointer}/{key}");
        }
    }
    for version in [json!(0), json!(2), json!(1.0), json!("1"), json!(null)] {
        let mut v = base.clone();
        v["schema_version"] = version;
        assert!(parse(&v).is_err());
    }
    for time in [json!(-1), json!(0.5), json!("0")] {
        let mut v = base.clone();
        v["snapshot"]["saved_ms"] = time;
        assert!(parse(&v).is_err());
    }
    for raw in [br#"{"schema_version":1,"schema_version":1,"snapshot":{"saved_ms":0,"workspaces":[],"groups":[],"focus":null}}"#.as_slice(),br#"{"schema_version":1,"snapshot":{"saved_ms":0,"workspaces":[],"groups":[],"focus":null,"focus":null}}"#] {assert!(SessionDocument::parse(raw).is_err());}
}
#[test]
fn nullable_current_fields_are_required_even_when_empty() {
    let base = value(Snapshot {
        saved_ms: 0,
        workspaces: vec![Workspace::single("/tmp".into(), "sh".into()).unwrap()],
        groups: vec![],
        focus: None,
    });
    for (pointer, field) in [
        ("/snapshot", "focus"),
        ("/snapshot/workspaces/0", "group_id"),
        ("/snapshot/workspaces/0", "project_dir"),
        ("/snapshot/workspaces/0/tabs/0", "zoomed_pane_id"),
        ("/snapshot/workspaces/0/tabs/0/panes/0", "label"),
    ] {
        assert!(parse(&base).is_ok());
        let mut v = base.clone();
        v.pointer_mut(pointer)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(parse(&v).is_err(), "{field}");
    }
}
#[test]
fn ids_are_globally_unique_and_non_nil() {
    let mut s = sample();
    s.workspaces[0].id = Uuid::nil();
    assert_eq!(SessionDocument::new(s), Err(Error::InvalidSession));
    let mut s = sample();
    s.groups[0].id = s.workspaces[0].id;
    s.workspaces[0].group_id = Some(s.groups[0].id);
    assert_eq!(SessionDocument::new(s), Err(Error::InvalidSession));
    let mut s = sample();
    s.workspaces.push(s.workspaces[0].clone());
    assert_eq!(SessionDocument::new(s), Err(Error::InvalidSession));
    let mut s = sample();
    let t = &mut s.workspaces[0].tabs[0];
    if let Layout::Split { id, .. } = &mut t.layout {
        *id = t.id;
    }
    assert_eq!(SessionDocument::new(s), Err(Error::InvalidSession));
}
#[test]
fn dangling_and_cross_scope_references_are_rejected() {
    for case in 0..7 {
        let mut s = sample();
        let missing = new_id().unwrap();
        match case {
            0 => s.workspaces[0].group_id = Some(missing),
            1 => s.workspaces[0].active_tab_id = missing,
            2 => s.workspaces[0].tabs[0].focused_pane_id = missing,
            3 => s.workspaces[0].tabs[0].zoomed_pane_id = Some(missing),
            4 => s.focus.as_mut().unwrap().workspace_id = missing,
            5 => s.focus.as_mut().unwrap().tab_id = missing,
            _ => s.focus.as_mut().unwrap().pane_id = missing,
        }
        assert_eq!(
            SessionDocument::new(s),
            Err(Error::InvalidSession),
            "case {case}"
        );
    }
    let mut s = sample();
    let w = Workspace::single("/tmp/other".into(), "sh".into()).unwrap();
    s.workspaces[0].tabs[0].focused_pane_id = w.tabs[0].panes[0].id;
    s.workspaces.push(w);
    assert_eq!(SessionDocument::new(s), Err(Error::InvalidSession));
}
#[test]
fn layout_requires_exact_pane_set_and_finite_ratio() {
    for ratio in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -0.1,
        0.0,
        1.0,
        1.1,
    ] {
        let mut s = sample();
        if let Layout::Split { ratio: r, .. } = &mut s.workspaces[0].tabs[0].layout {
            *r = ratio;
        }
        assert_eq!(SessionDocument::new(s), Err(Error::InvalidSession));
    }
    let mut s = sample();
    if let Layout::Split { first, second, .. } = &mut s.workspaces[0].tabs[0].layout {
        *second = first.clone();
    }
    assert_eq!(SessionDocument::new(s), Err(Error::InvalidSession));
    let mut s = sample();
    let t = &mut s.workspaces[0].tabs[0];
    t.layout = Layout::Pane {
        pane_id: t.panes[0].id,
    };
    assert_eq!(SessionDocument::new(s), Err(Error::InvalidSession));
    let mut s = sample();
    s.workspaces[0].tabs.clear();
    assert_eq!(SessionDocument::new(s), Err(Error::InvalidSession));
    let mut s = sample();
    s.workspaces[0].tabs[0].panes.clear();
    assert_eq!(SessionDocument::new(s), Err(Error::InvalidSession));
}
#[test]
fn multiple_workspaces_and_tabs_preserve_local_focus() {
    let mut s = sample();
    let w = Workspace::single("/other".into(), "sh".into()).unwrap();
    s.workspaces.push(w);
    let mut extra = Workspace::single("/third".into(), "sh".into()).unwrap();
    s.workspaces[0].tabs.push(extra.tabs.remove(0));
    let doc = SessionDocument::new(s).unwrap();
    assert_eq!(
        SessionDocument::parse(&doc.to_json().unwrap()).unwrap(),
        doc
    );
    let mut s = doc.into_snapshot();
    s.workspaces[0].active_tab_id = s.workspaces[0].tabs[1].id;
    assert_eq!(SessionDocument::new(s), Err(Error::InvalidSession));
}
#[test]
fn byte_text_entity_and_json_depth_limits() {
    assert_eq!(
        SessionDocument::parse(&vec![b' '; MAX_DOCUMENT_BYTES + 1]),
        Err(Error::LimitExceeded)
    );
    let raw = format!(
        "{}0{}",
        "[".repeat(MAX_JSON_DEPTH + 1),
        "]".repeat(MAX_JSON_DEPTH + 1)
    );
    assert_eq!(
        SessionDocument::parse(raw.as_bytes()),
        Err(Error::LimitExceeded)
    );
    let mut s = sample();
    s.workspaces[0].label = "x".repeat(MAX_TEXT_BYTES);
    assert!(SessionDocument::new(s.clone()).is_ok());
    s.workspaces[0].label.push('x');
    assert_eq!(SessionDocument::new(s), Err(Error::LimitExceeded));
    let mut s = Snapshot::empty(0);
    s.groups = (0..MAX_ENTITIES)
        .map(|_| Group {
            id: new_id().unwrap(),
            label: String::new(),
            collapsed: false,
        })
        .collect();
    assert!(SessionDocument::new(s.clone()).is_ok());
    s.groups.push(Group {
        id: new_id().unwrap(),
        label: String::new(),
        collapsed: false,
    });
    assert_eq!(SessionDocument::new(s), Err(Error::LimitExceeded));
    let mut s = Snapshot::empty(0);
    s.groups = (0..300)
        .map(|_| Group {
            id: new_id().unwrap(),
            label: "x".repeat(MAX_TEXT_BYTES),
            collapsed: false,
        })
        .collect();
    assert_eq!(SessionDocument::new(s), Err(Error::LimitExceeded));
}
fn chain(depth: usize) -> Snapshot {
    let mut w = Workspace::single("/tmp".into(), "sh".into()).unwrap();
    let t = &mut w.tabs[0];
    for _ in 1..depth {
        let id = new_id().unwrap();
        t.panes.push(Pane {
            id,
            label: None,
            content: PaneContent::Terminal {
                cwd: "/tmp".into(),
                shell: "sh".into(),
            },
        });
        t.layout = Layout::Split {
            id: new_id().unwrap(),
            direction: Direction::Right,
            ratio: 0.5,
            first: Box::new(t.layout.clone()),
            second: Box::new(Layout::Pane { pane_id: id }),
        };
    }
    Snapshot {
        saved_ms: 0,
        workspaces: vec![w],
        groups: vec![],
        focus: None,
    }
}
#[test]
fn layout_depth_boundary() {
    let doc = SessionDocument::new(chain(MAX_LAYOUT_DEPTH)).unwrap();
    assert!(SessionDocument::parse(&doc.to_json().unwrap()).is_ok());
    assert_eq!(
        SessionDocument::new(chain(MAX_LAYOUT_DEPTH + 1)),
        Err(Error::LimitExceeded)
    );
}
#[test]
fn malformed_json_and_nul_errors_do_not_expose_input() {
    for raw in [b"private-value".as_slice(),b"{",b"[]",b"null",b"{}",b"\xff",br#"{"schema_version":1,"snapshot":{"saved_ms":0,"workspaces":[],"groups":[],"focus":"\ud800"}}"#] {let error=SessionDocument::parse(raw).unwrap_err();assert!(!format!("{error:?} {error}").contains("private-value"));}
    let mut s = sample();
    s.workspaces[0].label = "private\0value".into();
    assert_eq!(SessionDocument::new(s), Err(Error::InvalidSession));
}
