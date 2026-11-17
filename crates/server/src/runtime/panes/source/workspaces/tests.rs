use super::*;
use crate::runtime::{
    Error,
    lifecycle::Clients,
    panes::source::{Publishing, Source},
};
use sodashitsu_domain::{Snapshot, Workspace};
use sodashitsu_extension_host::controller::{Controller, Options};
use std::sync::Arc;
struct Fixture {
    source: Source,
    controller: Controller,
    ids: [Uuid; 2],
}
impl Fixture {
    fn new() -> Self {
        let mut a = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        a.project_dir = Some("/project-a".into());
        let b = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let ids = [a.id, b.id];
        let mut s = Snapshot::empty(0);
        s.workspaces = vec![a, b];
        let source = Source::new(Arc::new(SessionDocument::new(s).unwrap()));
        let path = std::env::temp_dir().join(format!(
            "soda-pj-epoch-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let controller = Controller::new(Options::new(path.clone(), path.clone(), path)).unwrap();
        source.bind_scope(controller.link()).unwrap();
        Self {
            source,
            controller,
            ids,
        }
    }
    fn update(&self, edit: impl FnOnce(&mut Snapshot)) {
        let before = self.source.current().unwrap();
        let mut next = before.snapshot().clone();
        next.saved_ms += 1;
        edit(&mut next);
        self.source
            .publish(
                &before,
                Arc::new(SessionDocument::new(next).unwrap()),
                &Clients::new(),
            )
            .unwrap();
    }
    fn epoch(&self, index: usize) -> u64 {
        self.source.workspace_version(self.ids[index]).unwrap().1
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.controller.stop_now();
    }
}
#[test]
fn project_changes_unset_and_aba_never_restore_an_old_epoch() {
    let f = Fixture::new();
    let old = f.epoch(0);
    f.update(|s| s.workspaces[0].project_dir = Some("/project-b".into()));
    let b = f.epoch(0);
    assert!(b > old);
    f.update(|s| s.workspaces[0].project_dir = Some("/project-a".into()));
    let a = f.epoch(0);
    assert!(a > b);
    f.update(|s| s.workspaces[0].project_dir = None);
    let none = f.epoch(0);
    assert!(none > a);
    f.update(|s| s.workspaces[0].project_dir = Some("/project-a".into()));
    assert!(f.epoch(0) > none);
}
#[test]
fn unrelated_labels_cwd_focus_layout_and_other_project_preserve_target_epoch() {
    let f = Fixture::new();
    let old = f.epoch(0);
    f.update(|s| {
        s.workspaces[0].label = "renamed".into();
        s.workspaces[0].cwd = "/elsewhere".into();
        s.workspaces[0].tabs[0].panes[0].label = Some("label".into());
        s.workspaces[1].project_dir = Some("/other".into());
    });
    assert_eq!(f.epoch(0), old);
    assert!(f.epoch(1) > 1);
    let before = f.source.current().unwrap();
    let pane = before.snapshot().workspaces[1].tabs[0].panes[0].id;
    let changed = before
        .plan(sodashitsu_domain::Edit::FocusPane { pane_id: pane }, 10)
        .unwrap()
        .document;
    f.source
        .publish(&before, Arc::new(changed), &Clients::new())
        .unwrap();
    assert_eq!(f.epoch(0), old);
    let before = f.source.current().unwrap();
    let pane = before.snapshot().workspaces[0].tabs[0].panes[0].id;
    let changed = before
        .plan(
            sodashitsu_domain::Edit::SplitPane {
                pane_id: pane,
                direction: sodashitsu_domain::Direction::Right,
                ratio: 0.5,
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            },
            11,
        )
        .unwrap()
        .document;
    f.source
        .publish(&before, Arc::new(changed), &Clients::new())
        .unwrap();
    assert_eq!(f.epoch(0), old);
}
#[test]
fn deleted_workspace_is_absent_and_restored_document_gets_new_epoch() {
    let f = Fixture::new();
    let old = f.epoch(0);
    let saved = f.source.current().unwrap().snapshot().workspaces[0].clone();
    f.update(|s| {
        s.workspaces.remove(0);
    });
    assert!(matches!(
        f.source.workspace_version(f.ids[0]),
        Err(Error::NotFound)
    ));
    f.update(|s| s.workspaces.insert(0, saved));
    assert!(f.epoch(0) > old);
}
#[test]
fn same_project_publication_and_unconfigured_workspace_keep_epochs() {
    let f = Fixture::new();
    let a = f.epoch(0);
    let b = f.epoch(1);
    f.update(|_| {});
    assert_eq!(f.epoch(0), a);
    assert_eq!(f.epoch(1), b);
    assert!(matches!(
        f.source
            .workspace_version(sodashitsu_domain::new_id().unwrap()),
        Err(Error::NotFound)
    ));
}
#[test]
fn epoch_and_document_are_same_read_and_publication_conflict_is_transient() {
    let f = Fixture::new();
    let (before, epoch) = f.source.workspace_version(f.ids[0]).unwrap();
    let fence = Publishing::begin(&f.source.0.publishing);
    assert_eq!(f.source.with_current(&before, || 42), Err(Error::Conflict));
    drop(fence);
    assert_eq!(f.source.with_current(&before, || 42), Ok(42));
    f.update(|s| s.workspaces[0].project_dir = Some("/new".into()));
    let (current, now) = f.source.workspace_version(f.ids[0]).unwrap();
    assert!(now > epoch);
    assert_eq!(
        current.snapshot().workspaces[0].project_dir.as_deref(),
        Some("/new")
    );
    assert_eq!(
        before.snapshot().workspaces[0].project_dir.as_deref(),
        Some("/project-a")
    );
    assert_eq!(f.source.with_current(&before, || 42), Err(Error::Conflict));
}
