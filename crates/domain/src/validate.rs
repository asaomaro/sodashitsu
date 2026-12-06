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
fn extension_key(key: &str) -> Result<()> {
    if key.len() > MAX_EXTENSION_KEY_BYTES {
        return Err(Error::LimitExceeded);
    }
    if key.is_empty() || key.chars().any(char::is_control) {
        return Err(Error::InvalidSession);
    }
    Ok(())
}
fn view_id(id: &str) -> Result<()> {
    if !(1..=64).contains(&id.len())
        || !id
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
    {
        return Err(Error::InvalidSession);
    }
    Ok(())
}
pub(crate) fn snapshot(s: &Snapshot) -> Result<()> {
    if s.groups.len() > MAX_ENTITIES || s.workspaces.len() > MAX_ENTITIES {
        return Err(Error::LimitExceeded);
    }
    let mut ids = HashSet::new();
    let mut groups = HashSet::new();
    let mut pane_count = 0usize;
    let mut view_count = 0usize;
    for group in &s.groups {
        entity(&mut ids, group.id)?;
        groups.insert(group.id);
        text(&group.label, false)?;
    }
    for w in &s.workspaces {
        entity(&mut ids, w.id)?;
        text(&w.label, false)?;
        text(&w.cwd, true)?;
        if let Some(project) = &w.project_dir {
            if project.len() > MAX_PROJECT_BYTES {
                return Err(Error::LimitExceeded);
            }
            if project.chars().any(char::is_control) || !std::path::Path::new(project).is_absolute()
            {
                return Err(Error::InvalidSession);
            }
        }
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
            pane_count += tab.panes.len();
            view_count += tab.views.len();
            if pane_count > MAX_PANES || view_count > MAX_VIEWS || tab.views.len() > MAX_TAB_VIEWS {
                return Err(Error::LimitExceeded);
            }
            let mut panes = HashSet::new();
            for pane in &tab.panes {
                entity(&mut ids, pane.id)?;
                panes.insert(pane.id);
                if let Some(label) = &pane.label {
                    text(label, false)?;
                }
                match &pane.content {
                    PaneContent::Terminal { cwd, shell } => {
                        text(cwd, true)?;
                        text(shell, true)?;
                    }
                    PaneContent::App { binding } => {
                        entity(&mut ids, binding.id)?;
                        extension_key(&binding.extension_key)?;
                    }
                }
            }
            if tab.app_perspective.is_some()
                && tab
                    .panes
                    .iter()
                    .filter(|p| matches!(p.content, PaneContent::App { .. }))
                    .count()
                    != 1
            {
                return Err(Error::InvalidSession);
            }
            if !panes.contains(&tab.focused_pane_id)
                || tab.zoomed_pane_id.is_some_and(|id| !panes.contains(&id))
            {
                return Err(Error::InvalidSession);
            }
            for view in &tab.views {
                entity(&mut ids, view.id)?;
                extension_key(&view.extension_key)?;
                view_id(&view.view_id)?;
                if !panes.contains(&view.pane_id) {
                    return Err(Error::InvalidSession);
                }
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
