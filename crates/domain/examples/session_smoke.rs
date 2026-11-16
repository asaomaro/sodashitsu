use sodashitsu_domain::*;
fn main() -> Result<()> {
    let mut w = Workspace::single("/native-smoke/操舵室".into(), "sh".into())?;
    let group = Group {
        id: new_id()?,
        label: "group".into(),
        collapsed: false,
    };
    w.group_id = Some(group.id);
    let pane = Pane {
        id: new_id()?,
        label: Some("second".into()),
        content: PaneContent::Terminal {
            cwd: w.cwd.clone(),
            shell: "sh".into(),
        },
    };
    let tab = &mut w.tabs[0];
    tab.layout = Layout::Split {
        id: new_id()?,
        direction: Direction::Right,
        ratio: 0.4,
        first: Box::new(tab.layout.clone()),
        second: Box::new(Layout::Pane { pane_id: pane.id }),
    };
    tab.focused_pane_id = pane.id;
    tab.zoomed_pane_id = Some(pane.id);
    tab.panes.push(pane);
    let focus = Focus {
        workspace_id: w.id,
        tab_id: tab.id,
        pane_id: tab.focused_pane_id,
    };
    let s = Snapshot {
        saved_ms: 0,
        workspaces: vec![w],
        groups: vec![group],
        focus: Some(focus),
    };
    let doc = SessionDocument::new(s.clone())?;
    assert_eq!(SessionDocument::parse(&doc.to_json()?)?.snapshot(), &s);
    let mut invalid = s;
    invalid.workspaces[0].active_tab_id = new_id()?;
    assert!(SessionDocument::new(invalid).is_err());
    assert!(SessionDocument::parse(b"{}").is_err());
    println!(
        "native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)"
    );
    Ok(())
}
