use crate::*;
use std::collections::HashSet;
use uuid::Uuid;
fn text(s: &str, nonempty: bool) -> Result<()> {
    if s.len() > MAX_TEXT_BYTES {
        return Err(Error::LimitExceeded);
    }
    if (nonempty && s.is_empty()) || s.contains('\0') {
        return Err(Error::InvalidSession);
    }
    Ok(())
}
fn entity(ids: &mut HashSet<Uuid>, id: Uuid) -> Result<()> {
    if id.is_nil() || !ids.insert(id) {
        return Err(Error::InvalidSession);
    }
    if ids.len() > MAX_ENTITIES {
        return Err(Error::LimitExceeded);
    }
    Ok(())
}
fn layout(
    node: &Layout,
    depth: usize,
    ids: &mut HashSet<Uuid>,
    panes: &HashSet<Uuid>,
    leaves: &mut HashSet<Uuid>,
) -> Result<()> {
    if depth > MAX_LAYOUT_DEPTH {
        return Err(Error::LimitExceeded);
    }
    match node {
        Layout::Pane { pane_id } => {
            if !panes.contains(pane_id) || !leaves.insert(*pane_id) {
                return Err(Error::InvalidSession);
            }
        }
        Layout::Split {
            id,
            ratio,
            first,
            second,
            ..
        } => {
            entity(ids, *id)?;
            if !ratio.is_finite() || *ratio <= 0.0 || *ratio >= 1.0 {
                return Err(Error::InvalidSession);
            }
            layout(first, depth + 1, ids, panes, leaves)?;
            layout(second, depth + 1, ids, panes, leaves)?;
        }
    }
    Ok(())
}
pub(crate) fn snapshot(s: &Snapshot) -> Result<()> {
    if s.groups.len() > MAX_ENTITIES || s.workspaces.len() > MAX_ENTITIES {
        return Err(Error::LimitExceeded);
    }
    let mut ids = HashSet::new();
    let mut groups = HashSet::new();
    for group in &s.groups {
        entity(&mut ids, group.id)?;
        groups.insert(group.id);
        text(&group.label, false)?;
    }
    for w in &s.workspaces {
        entity(&mut ids, w.id)?;
        text(&w.label, false)?;
        text(&w.cwd, true)?;
        if w.group_id.is_some_and(|id| !groups.contains(&id)) || w.tabs.is_empty() {
            return Err(Error::InvalidSession);
        }
        if w.tabs.len() > MAX_ENTITIES {
            return Err(Error::LimitExceeded);
        }
        if !w.tabs.iter().any(|t| t.id == w.active_tab_id) {
            return Err(Error::InvalidSession);
        }
        for tab in &w.tabs {
            entity(&mut ids, tab.id)?;
            text(&tab.label, false)?;
            if tab.panes.is_empty() {
                return Err(Error::InvalidSession);
            }
            if tab.panes.len() > MAX_ENTITIES {
                return Err(Error::LimitExceeded);
            }
            let mut panes = HashSet::new();
            for pane in &tab.panes {
                entity(&mut ids, pane.id)?;
                panes.insert(pane.id);
                if let Some(label) = &pane.label {
                    text(label, false)?;
                }
                text(&pane.cwd, true)?;
                text(&pane.shell, true)?;
            }
            if !panes.contains(&tab.focused_pane_id)
                || tab.zoomed_pane_id.is_some_and(|id| !panes.contains(&id))
            {
                return Err(Error::InvalidSession);
            }
            let mut leaves = HashSet::new();
            layout(&tab.layout, 1, &mut ids, &panes, &mut leaves)?;
            if leaves != panes {
                return Err(Error::InvalidSession);
            }
        }
    }
    if let Some(focus) = &s.focus {
        let workspace = s
            .workspaces
            .iter()
            .find(|w| w.id == focus.workspace_id)
            .ok_or(Error::InvalidSession)?;
        let tab = workspace
            .tabs
            .iter()
            .find(|t| t.id == focus.tab_id)
            .ok_or(Error::InvalidSession)?;
        if workspace.active_tab_id != focus.tab_id || tab.focused_pane_id != focus.pane_id {
            return Err(Error::InvalidSession);
        }
    }
    Ok(())
}
