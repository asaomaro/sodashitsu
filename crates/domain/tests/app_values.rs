use serde_json::{Value, json};
use sodashitsu_domain::*;
use uuid::Uuid;

fn sample() -> Snapshot {
    let mut w = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    w.project_dir = Some(std::env::temp_dir().to_str().unwrap().into());
    let pane = &mut w.tabs[0].panes[0];
    pane.content = PaneContent::App {
        binding: AppBinding {
            id: new_id().unwrap(),
            extension_key: "opaque:private-app-key".into(),
        },
    };
    let pane_id = pane.id;
    for placement in [
        ViewPlacement::Left,
        ViewPlacement::Right,
        ViewPlacement::Top,
        ViewPlacement::Bottom,
        ViewPlacement::Float,
        ViewPlacement::BandTop,
        ViewPlacement::BandBottom,
    ] {
        w.tabs[0].views.push(ViewBinding {
            id: new_id().unwrap(),
            extension_key: "opaque:private-view-key".into(),
            view_id: "private-view".into(),
            target: ViewTarget::Tab,
            pane_id,
            placement,
        });
    }
    Snapshot {
        saved_ms: 123,
        workspaces: vec![w],
        groups: vec![],
        focus: None,
    }
}
fn wire() -> Value {
    serde_json::to_value(SessionDocument::new(sample()).unwrap()).unwrap()
}
fn parse(v: &Value) -> Result<SessionDocument> {
    SessionDocument::parse(&serde_json::to_vec(v).unwrap())
}

#[test]
fn current_content_project_and_all_placements_roundtrip_without_reassigning_ids() {
    let s = sample();
    let doc = SessionDocument::new(s.clone()).unwrap();
    assert_eq!(
        SessionDocument::parse(&doc.to_json().unwrap())
            .unwrap()
            .snapshot(),
        &s
    );
    assert!(
        s.workspaces[0].tabs[0].panes[0]
            .content
            .terminal()
            .is_none()
    );
    for v in &s.workspaces[0].tabs[0].views {
        assert_eq!(v.display_name(), v.id.to_string().replace('-', ""));
        assert_eq!(v.display_name().len(), 32);
    }
    let w = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
    assert_eq!(w.project_dir, None);
    assert!(w.tabs[0].views.is_empty());
    assert_eq!(
        w.tabs[0].panes[0].content.terminal(),
        Some(("/tmp", "/bin/sh"))
    );
}
#[test]
fn app_wire_requires_every_current_field_and_rejects_unknown_or_old_pane_shape() {
    let base = wire();
    for path in [
        "/snapshot/workspaces/0",
        "/snapshot/workspaces/0/tabs/0",
        "/snapshot/workspaces/0/tabs/0/panes/0",
        "/snapshot/workspaces/0/tabs/0/panes/0/content",
        "/snapshot/workspaces/0/tabs/0/panes/0/content/binding",
        "/snapshot/workspaces/0/tabs/0/views/0",
    ] {
        for key in base.pointer(path).unwrap().as_object().unwrap().keys() {
            let mut v = base.clone();
            v.pointer_mut(path)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove(key);
            assert!(parse(&v).is_err(), "missing {path}/{key}");
        }
        let mut v = base.clone();
        v.pointer_mut(path)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert("unexpected".into(), json!(true));
        assert!(parse(&v).is_err(), "unknown {path}");
    }
    for kind in ["terminal", "unknown", "App"] {
        let mut v = base.clone();
        v["snapshot"]["workspaces"][0]["tabs"][0]["panes"][0]["content"]["kind"] = json!(kind);
        assert!(parse(&v).is_err());
    }
    let mut v = base;
    let p = v["snapshot"]["workspaces"][0]["tabs"][0]["panes"][0]
        .as_object_mut()
        .unwrap();
    p.remove("content");
    p.insert("cwd".into(), json!("/tmp"));
    p.insert("shell".into(), json!("/bin/sh"));
    assert!(parse(&v).is_err(), "old shape is not current data");
}
#[test]
fn project_key_and_declaration_bounds_are_validated_without_granting_authority() {
    let mut s = sample();
    s.workspaces[0].project_dir = Some(format!("/{}", "x".repeat(MAX_PROJECT_BYTES - 1)));
    assert!(SessionDocument::new(s.clone()).is_ok());
    s.workspaces[0].project_dir.as_mut().unwrap().push('x');
    assert_eq!(SessionDocument::new(s), Err(Error::LimitExceeded));
    for p in ["", "relative", "/private\nproject", "/private\u{7f}project"] {
        let mut s = sample();
        s.workspaces[0].project_dir = Some(p.into());
        assert_eq!(SessionDocument::new(s), Err(Error::InvalidSession));
    }
    for key in ["", "private\nkey", "private\u{7f}key"] {
        for main in [true, false] {
            let mut s = sample();
            let t = &mut s.workspaces[0].tabs[0];
            if main {
                let PaneContent::App { binding } = &mut t.panes[0].content else {
                    unreachable!()
                };
                binding.extension_key = key.into();
            } else {
                t.views[0].extension_key = key.into();
            }
            assert_eq!(SessionDocument::new(s), Err(Error::InvalidSession));
        }
    }
    for n in [MAX_EXTENSION_KEY_BYTES, MAX_EXTENSION_KEY_BYTES + 1] {
        let mut s = sample();
        let t = &mut s.workspaces[0].tabs[0];
        let PaneContent::App { binding } = &mut t.panes[0].content else {
            unreachable!()
        };
        binding.extension_key = "k".repeat(n);
        t.views[0].extension_key = "k".repeat(n);
        assert_eq!(
            SessionDocument::new(s).is_ok(),
            n == MAX_EXTENSION_KEY_BYTES
        );
    }
    for id in ["", "Upper", "_prefix", "bad.name", "日本語"] {
        let mut s = sample();
        s.workspaces[0].tabs[0].views[0].view_id = id.into();
        assert_eq!(SessionDocument::new(s), Err(Error::InvalidSession));
    }
    for n in [64, 65] {
        let mut s = sample();
        s.workspaces[0].tabs[0].views[0].view_id = "a".repeat(n);
        assert_eq!(SessionDocument::new(s).is_ok(), n == 64);
    }
}
#[test]
fn instances_share_global_uuid_uniqueness_and_require_a_real_same_tab_anchor() {
    for case in 0..6 {
        let mut s = sample();
        let other = Workspace::single("/other".into(), "sh".into()).unwrap();
        let foreign = other.tabs[0].panes[0].id;
        s.workspaces.push(other);
        let t = &mut s.workspaces[0].tabs[0];
        match case {
            0 => t.views[0].id = Uuid::nil(),
            1 => t.views[0].id = t.panes[0].id,
            2 => t.views[1].id = t.views[0].id,
            3 => t.views[0].pane_id = foreign,
            4 => t.views[0].pane_id = new_id().unwrap(),
            _ => {
                let PaneContent::App { binding } = &mut t.panes[0].content else {
                    unreachable!()
                };
                binding.id = t.views[0].id;
            }
        }
        assert_eq!(
            SessionDocument::new(s),
            Err(Error::InvalidSession),
            "case {case}"
        );
    }
}
#[test]
fn total_panes_and_per_tab_and_total_views_have_distinct_budgets() {
    let mut s = Snapshot::empty(0);
    for _ in 0..MAX_PANES {
        s.workspaces
            .push(Workspace::single("/tmp".into(), "sh".into()).unwrap());
    }
    assert!(SessionDocument::new(s.clone()).is_ok());
    s.workspaces
        .push(Workspace::single("/tmp".into(), "sh".into()).unwrap());
    assert_eq!(SessionDocument::new(s), Err(Error::LimitExceeded));
    let mut s = sample();
    let t = &mut s.workspaces[0].tabs[0];
    let mut extra = t.views[0].clone();
    extra.id = new_id().unwrap();
    t.views.push(extra.clone());
    assert!(SessionDocument::new(s.clone()).is_ok());
    extra.id = new_id().unwrap();
    s.workspaces[0].tabs[0].views.push(extra);
    assert_eq!(SessionDocument::new(s), Err(Error::LimitExceeded));
    let mut s = Snapshot::empty(0);
    for _ in 0..8 {
        let mut w = sample().workspaces.remove(0);
        let mut v = w.tabs[0].views[0].clone();
        v.id = new_id().unwrap();
        w.tabs[0].views.push(v);
        s.workspaces.push(w);
    }
    assert!(SessionDocument::new(s.clone()).is_ok());
    let mut w = sample().workspaces.remove(0);
    w.tabs[0].views.truncate(1);
    s.workspaces.push(w);
    assert_eq!(SessionDocument::new(s), Err(Error::LimitExceeded));
}
#[test]
fn binding_debug_does_not_disclose_author_key_or_view_name() {
    let s = sample();
    let t = &s.workspaces[0].tabs[0];
    let text = format!("{:?} {:?}", t.panes[0].content, t.views);
    for secret in [
        "opaque:private-app-key",
        "opaque:private-view-key",
        "private-view",
    ] {
        assert!(!text.contains(secret), "author metadata leaked");
    }
}
