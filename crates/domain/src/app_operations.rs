//! Typed planning inputs for the server's separately guarded app admission.
//! Deliberately not Deserialize: the ordinary topology endpoint must not bypass
//! current declaration, connection grant and revision checks.
use super::*;

/// Admission is a separate runtime decision, never implicit wire deserialization.
/// ```compile_fail
/// let _: sodashitsu_domain::AppEdit = serde_json::from_str("{}").unwrap();
/// ```
#[derive(Clone)]
pub enum AppEdit {
    Create {
        workspace_id: Uuid,
        extension_key: String,
        label: String,
        cwd: String,
        shell: String,
    },
    SetPerspective {
        tab_id: Uuid,
        perspective: AppPerspective,
    },
    AddView {
        tab_id: Uuid,
        extension_key: String,
        view_id: String,
        target: ViewTarget,
        pane_id: Uuid,
        placement: ViewPlacement,
    },
    RemoveView {
        instance_id: Uuid,
    },
    MoveView {
        instance_id: Uuid,
        placement: ViewPlacement,
    },
    SetProject {
        workspace_id: Uuid,
        project_dir: Option<String>,
    },
}
fn view_at(s: &Snapshot, id: Uuid) -> EditResult<(usize, usize, usize)> {
    for (w, workspace) in s.workspaces.iter().enumerate() {
        for (t, tab) in workspace.tabs.iter().enumerate() {
            if let Some(v) = tab.views.iter().position(|view| view.id == id) {
                return Ok((w, t, v));
            }
        }
    }
    Err(EditError::NotFound)
}
impl SessionDocument {
    /// Pure plan only. The caller must separately admit current authority and
    /// declaration before committing any filesystem or process effects.
    pub fn plan_app(&self, edit: AppEdit, saved_ms: u64) -> EditResult<Change> {
        let mut s = self.snapshot().clone();
        s.saved_ms = saved_ms;
        let mut added = vec![];
        let outcome = match edit {
            AppEdit::Create {
                workspace_id,
                extension_key,
                label,
                cwd,
                shell,
            } => {
                let w = s
                    .workspaces
                    .iter()
                    .position(|w| w.id == workspace_id)
                    .ok_or(EditError::NotFound)?;
                let tab_id = new_id()?;
                let pane_id = new_id()?;
                let instance_id = new_id()?;
                let worker_id = new_id()?;
                let split_id = new_id()?;
                let worker = Pane {
                    id: worker_id,
                    label: None,
                    content: PaneContent::Terminal { cwd, shell },
                };
                let pane = Pane {
                    id: pane_id,
                    label: None,
                    content: PaneContent::App {
                        binding: AppBinding {
                            id: instance_id,
                            extension_key,
                        },
                    },
                };
                s.workspaces[w].tabs.push(Tab {
                    id: tab_id,
                    label,
                    focused_pane_id: worker_id,
                    zoomed_pane_id: None,
                    layout: Layout::Split {
                        id: split_id,
                        direction: Direction::Right,
                        ratio: 0.5,
                        first: Box::new(Layout::Pane { pane_id: worker_id }),
                        second: Box::new(Layout::Pane { pane_id }),
                    },
                    panes: vec![worker.clone(), pane.clone()],
                    views: vec![],
                    app_perspective: Some(AppPerspective::App),
                });
                let t = s.workspaces[w].tabs.len() - 1;
                set_focus(&mut s, w, t, worker_id);
                added.push(pane);
                added.push(worker);
                EditOutcome::App {
                    tab_id,
                    pane_id,
                    instance_id,
                }
            }
            AppEdit::SetPerspective {
                tab_id,
                perspective,
            } => {
                let (w, t) = tab_at(&s, tab_id)?;
                let tab = &mut s.workspaces[w].tabs[t];
                if tab
                    .panes
                    .iter()
                    .filter(|p| matches!(p.content, PaneContent::App { .. }))
                    .count()
                    != 1
                {
                    return Err(EditError::InvalidInput);
                }
                let changed = tab.app_perspective != Some(perspective);
                tab.app_perspective = Some(perspective);
                EditOutcome::Updated { updated: changed }
            }
            AppEdit::AddView {
                tab_id,
                extension_key,
                view_id,
                target,
                pane_id,
                placement,
            } => {
                let (w, t) = tab_at(&s, tab_id)?;
                let tab = &mut s.workspaces[w].tabs[t];
                if !tab.panes.iter().any(|pane| pane.id == pane_id) {
                    return Err(EditError::InvalidInput);
                }
                let instance_id = new_id()?;
                tab.views.push(ViewBinding {
                    id: instance_id,
                    extension_key,
                    view_id,
                    target,
                    pane_id,
                    placement,
                });
                EditOutcome::View { instance_id }
            }
            AppEdit::RemoveView { instance_id } => {
                let (w, t, v) = view_at(&s, instance_id)?;
                s.workspaces[w].tabs[t].views.remove(v);
                EditOutcome::Closed { closed: true }
            }
            AppEdit::MoveView {
                instance_id,
                placement,
            } => {
                let (w, t, v) = view_at(&s, instance_id)?;
                let view = &mut s.workspaces[w].tabs[t].views[v];
                let changed = view.placement != placement;
                view.placement = placement;
                EditOutcome::Updated { updated: changed }
            }
            AppEdit::SetProject {
                workspace_id,
                project_dir,
            } => {
                let workspace = s
                    .workspaces
                    .iter_mut()
                    .find(|w| w.id == workspace_id)
                    .ok_or(EditError::NotFound)?;
                let changed = workspace.project_dir != project_dir;
                workspace.project_dir = project_dir;
                EditOutcome::Updated { updated: changed }
            }
        };
        let mut document = SessionDocument::new(s)?;
        document.set_desktop_bindings(self.desktop_bindings().to_vec())?;
        document.set_ungrouped_before_group_id(self.ungrouped_before_group_id())?;
        Ok(Change {
            document,
            added,
            removed: vec![],
            outcome,
        })
    }
}
