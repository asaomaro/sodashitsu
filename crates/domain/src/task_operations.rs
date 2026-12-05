//! Background task topology planning. Admission and activation belong to the server.
use super::*;

/// Private-route typed intent, deliberately absent from the public Edit JSON.
/// It creates an unstarted ordinary shell pane, never persisted task arguments.
/// ```compile_fail
/// let _: sodashitsu_domain::TaskPane = serde_json::from_str("{}").unwrap();
/// ```
pub struct TaskPane {
    pub workspace_id: Uuid,
    pub tab_id: Uuid,
    pub pane_id: Uuid,
    pub project_dir: String,
}
impl SessionDocument {
    /// Pure background plan. Callers must authorize the actual run and current
    /// instance before saving, then reauthorize before initial agent activation.
    pub fn plan_task_pane(&self, target: TaskPane, saved_ms: u64) -> EditResult<Change> {
        let mut snapshot = self.snapshot().clone();
        let (w, t, _) = pane_at(&snapshot, target.pane_id)?;
        if snapshot.workspaces[w].id != target.workspace_id
            || snapshot.workspaces[w].tabs[t].id != target.tab_id
            || snapshot.workspaces[w].project_dir.as_deref() != Some(target.project_dir.as_str())
        {
            return Err(EditError::Conflict);
        }
        let pane = Pane {
            id: new_id()?,
            label: Some("タスク".into()),
            content: PaneContent::Terminal {
                cwd: target.project_dir,
                shell: "/bin/sh".into(),
            },
        };
        let split_id = new_id()?;
        let tab = &mut snapshot.workspaces[w].tabs[t];
        if !split_leaf(
            &mut tab.layout,
            target.pane_id,
            pane.id,
            split_id,
            Direction::Right,
            0.5,
        ) {
            return Err(EditError::Conflict);
        }
        tab.zoomed_pane_id = None;
        tab.panes.push(pane.clone());
        // Keep global focus, active tab and this tab's focused pane unchanged.
        snapshot.saved_ms = saved_ms;
        let mut document = SessionDocument::new(snapshot)?;
        document.set_desktop_bindings(self.desktop_bindings().to_vec())?;
        document.set_ungrouped_before_group_id(self.ungrouped_before_group_id())?;
        Ok(Change {
            document,
            added: vec![pane.clone()],
            removed: vec![],
            outcome: EditOutcome::Split {
                pane_id: pane.id,
                split_id,
            },
        })
    }
}
