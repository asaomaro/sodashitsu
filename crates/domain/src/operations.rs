//! Current native topology intents. Planning has no process or filesystem effects.
use crate::*;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeSet;
use uuid::Uuid;

fn id<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Uuid, D::Error> {
    let text = String::deserialize(d)?;
    let value = Uuid::parse_str(&text).map_err(serde::de::Error::custom)?;
    if value.is_nil() || value.to_string() != text {
        return Err(serde::de::Error::custom("expected canonical nonnil UUID"));
    }
    Ok(value)
}
fn optional_id<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<Uuid>, D::Error> {
    #[derive(Deserialize)]
    struct Id(#[serde(deserialize_with = "id")] Uuid);
    Ok(Option::<Id>::deserialize(d)?.map(|v| v.0))
}
fn expected_ids<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Vec<Uuid>>, D::Error> {
    #[derive(Deserialize)]
    struct Id(#[serde(deserialize_with = "id")] Uuid);
    let values = Option::<Vec<Id>>::deserialize(d)?;
    if values
        .as_ref()
        .is_some_and(|values| values.len() > MAX_ENTITIES)
    {
        return Err(serde::de::Error::custom("expected pane budget"));
    }
    Ok(values.map(|values| values.into_iter().map(|v| v.0).collect()))
}
pub fn default_workspace_label(cwd: &str) -> String {
    let trimmed = cwd.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return "workspace".to_owned();
    }
    let path = std::path::Path::new(trimmed);
    let base = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("workspace");
    if let Some(branch) = git_branch_for(path)
        && !matches!(branch.as_str(), "main" | "master")
    {
        return format!("{base} ({branch})");
    }
    base.to_owned()
}

fn git_branch_for(dir: &std::path::Path) -> Option<String> {
    let dot_git = dir.join(".git");
    let head_path = if dot_git.is_dir() {
        dot_git.join("HEAD")
    } else if dot_git.is_file() {
        let raw = std::fs::read_to_string(&dot_git).ok()?;
        let gitdir = raw.trim().strip_prefix("gitdir:")?.trim();
        let resolved = if std::path::Path::new(gitdir).is_absolute() {
            std::path::PathBuf::from(gitdir)
        } else {
            dir.join(gitdir)
        };
        resolved.join("HEAD")
    } else {
        return None;
    };
    let head = std::fs::read_to_string(head_path).ok()?;
    let branch = head
        .trim()
        .strip_prefix("ref: refs/heads/")?
        .trim()
        .to_owned();
    (!branch.is_empty() && branch.len() <= 64).then_some(branch)
}

fn nullable_text<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<String>, D::Error> {
    Option::<String>::deserialize(d)
}
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    #[serde(skip_deserializing)]
    WorkspaceOrganization(OrganizationEdit),
    AddWorkspace {
        cwd: String,
        shell: String,
    },
    RenameWorkspace {
        #[serde(deserialize_with = "id")]
        workspace_id: Uuid,
        label: String,
    },
    CloseWorkspace {
        #[serde(deserialize_with = "id")]
        workspace_id: Uuid,
    },
    #[serde(skip_deserializing)]
    CloseWorkspaces {
        workspace_ids: Vec<Uuid>,
    },
    AddTab {
        #[serde(deserialize_with = "id")]
        workspace_id: Uuid,
        cwd: String,
        shell: String,
    },
    SplitPane {
        #[serde(deserialize_with = "id")]
        pane_id: Uuid,
        direction: Direction,
        ratio: f64,
        cwd: String,
        shell: String,
    },
    ClosePane {
        #[serde(deserialize_with = "id")]
        pane_id: Uuid,
    },
    #[serde(skip_deserializing)]
    SplitCommandPane {
        pane_id: Uuid,
        cwd: String,
        shell: String,
    },
    #[serde(skip_deserializing)]
    CloseCommandPane {
        pane_id: Uuid,
        origin: Uuid,
        previous_zoom: Option<Uuid>,
    },
    CloseTab {
        #[serde(deserialize_with = "id")]
        tab_id: Uuid,
        #[serde(deserialize_with = "expected_ids")]
        expected_pane_ids: Option<Vec<Uuid>>,
    },
    FocusPane {
        #[serde(deserialize_with = "id")]
        pane_id: Uuid,
    },
    RenameTab {
        #[serde(deserialize_with = "id")]
        tab_id: Uuid,
        label: String,
    },
    RenamePane {
        #[serde(deserialize_with = "id")]
        pane_id: Uuid,
        #[serde(deserialize_with = "nullable_text")]
        label: Option<String>,
    },
    MoveTab {
        #[serde(deserialize_with = "id")]
        tab_id: Uuid,
        #[serde(deserialize_with = "optional_id")]
        before_id: Option<Uuid>,
    },
    ResizeSplit {
        #[serde(deserialize_with = "id")]
        split_id: Uuid,
        ratio: f64,
    },
    #[serde(skip_deserializing)]
    SwapPanes {
        source: Uuid,
        target: Uuid,
    },
    #[serde(skip_deserializing)]
    MovePaneToEdge {
        source: Uuid,
        target: Uuid,
        split_id: Uuid,
        edge: Edge,
    },
    #[serde(skip_deserializing)]
    MoveTerminalPane {
        source: Uuid,
        workspace_id: Uuid,
        tab_id: Option<Uuid>,
        reserved_id: Uuid,
    },
    #[serde(skip_deserializing)]
    ReplacePane {
        source: Uuid,
        target: Uuid,
    },
    ZoomPane {
        #[serde(deserialize_with = "id")]
        pane_id: Uuid,
        enabled: bool,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
    Up,
    Down,
}

/// The immediate split containing this leaf, if one exists.
pub fn nearest_parent_split(node: &Layout, pane: Uuid) -> Option<(Uuid, Direction, f64)> {
    match node {
        Layout::Pane { .. } => None,
        Layout::Split {
            id,
            direction,
            ratio,
            first,
            second,
        } => {
            if matches!(first.as_ref(), Layout::Pane { pane_id } if *pane_id == pane)
                || matches!(second.as_ref(), Layout::Pane { pane_id } if *pane_id == pane)
            {
                Some((*id, *direction, *ratio))
            } else {
                nearest_parent_split(first, pane).or_else(|| nearest_parent_split(second, pane))
            }
        }
    }
}
fn swap_leaves(node: &mut Layout, source: Uuid, target: Uuid) {
    match node {
        Layout::Pane { pane_id } => {
            if *pane_id == source {
                *pane_id = target;
            } else if *pane_id == target {
                *pane_id = source;
            }
        }
        Layout::Split { first, second, .. } => {
            swap_leaves(first, source, target);
            swap_leaves(second, source, target);
        }
    }
}
fn contains_split(node: &Layout, id: Uuid) -> bool {
    match node {
        Layout::Pane { .. } => false,
        Layout::Split {
            id: current,
            first,
            second,
            ..
        } => *current == id || contains_split(first, id) || contains_split(second, id),
    }
}
fn contains_entity(s: &Snapshot, id: Uuid) -> bool {
    id.is_nil()
        || s.groups.iter().any(|g| g.id == id)
        || s.workspaces.iter().any(|w| {
            w.id == id
                || w.tabs.iter().any(|t| {
                    t.id == id
                || contains_split(&t.layout, id)
                || t.views.iter().any(|v| v.id == id)
                || t.panes.iter().any(|p| {
                    p.id == id
                        || matches!(&p.content, PaneContent::App { binding } if binding.id == id)
                })
                })
        })
}
fn insert_edge(node: &mut Layout, target: Uuid, source: Uuid, split_id: Uuid, edge: Edge) -> bool {
    match node {
        Layout::Pane { pane_id } if *pane_id == target => {
            let (first, second) = if matches!(edge, Edge::Left | Edge::Up) {
                (source, target)
            } else {
                (target, source)
            };
            *node = Layout::Split {
                id: split_id,
                direction: if matches!(edge, Edge::Left | Edge::Right) {
                    Direction::Right
                } else {
                    Direction::Down
                },
                ratio: 0.5,
                first: Box::new(Layout::Pane { pane_id: first }),
                second: Box::new(Layout::Pane { pane_id: second }),
            };
            true
        }
        Layout::Split { first, second, .. } => {
            insert_edge(first, target, source, split_id, edge)
                || insert_edge(second, target, source, split_id, edge)
        }
        _ => false,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditError {
    InvalidInput,
    Conflict,
    NotFound,
    Limit,
    Entropy,
}
impl From<Error> for EditError {
    fn from(error: Error) -> Self {
        match error {
            Error::LimitExceeded => Self::Limit,
            Error::Entropy => Self::Entropy,
            _ => Self::InvalidInput,
        }
    }
}
#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum EditOutcome {
    Workspace {
        workspace_id: Uuid,
        tab_id: Uuid,
        pane_id: Uuid,
    },
    Tab {
        tab_id: Uuid,
        pane_id: Uuid,
    },
    Split {
        pane_id: Uuid,
        split_id: Uuid,
    },
    App {
        tab_id: Uuid,
        pane_id: Uuid,
        instance_id: Uuid,
    },
    View {
        instance_id: Uuid,
    },
    Closed {
        closed: bool,
    },
    Updated {
        updated: bool,
    },
}
pub struct Change {
    pub document: SessionDocument,
    pub added: Vec<Pane>,
    pub removed: Vec<Uuid>,
    pub outcome: EditOutcome,
}
#[path = "app_operations.rs"]
mod apps;
pub use apps::AppEdit;
#[path = "task_operations.rs"]
mod tasks;
pub use tasks::TaskPane;

type EditResult<T> = std::result::Result<T, EditError>;
fn pane_at(s: &Snapshot, id: Uuid) -> EditResult<(usize, usize, usize)> {
    for (w, workspace) in s.workspaces.iter().enumerate() {
        for (t, tab) in workspace.tabs.iter().enumerate() {
            if let Some(p) = tab.panes.iter().position(|pane| pane.id == id) {
                return Ok((w, t, p));
            }
        }
    }
    Err(EditError::NotFound)
}
fn tab_at(s: &Snapshot, id: Uuid) -> EditResult<(usize, usize)> {
    s.workspaces
        .iter()
        .enumerate()
        .find_map(|(w, workspace)| {
            workspace
                .tabs
                .iter()
                .position(|tab| tab.id == id)
                .map(|t| (w, t))
        })
        .ok_or(EditError::NotFound)
}
fn set_focus(s: &mut Snapshot, w: usize, t: usize, pane_id: Uuid) {
    let workspace = &mut s.workspaces[w];
    workspace.active_tab_id = workspace.tabs[t].id;
    let tab = &mut workspace.tabs[t];
    tab.focused_pane_id = pane_id;
    if tab.zoomed_pane_id.is_some_and(|id| id != pane_id) {
        tab.zoomed_pane_id = None;
    }
    s.focus = Some(Focus {
        workspace_id: workspace.id,
        tab_id: tab.id,
        pane_id,
    });
}
fn repair_focus(s: &mut Snapshot) {
    let Some(focus) = &s.focus else {
        return;
    };
    let Some(workspace) = s.workspaces.iter().find(|w| w.id == focus.workspace_id) else {
        s.focus = None;
        return;
    };
    let tab = workspace
        .tabs
        .iter()
        .find(|t| t.id == workspace.active_tab_id)
        .expect("active tab");
    s.focus = Some(Focus {
        workspace_id: workspace.id,
        tab_id: tab.id,
        pane_id: tab.focused_pane_id,
    });
}
fn remove_tab(s: &mut Snapshot, w: usize, t: usize) -> Vec<Uuid> {
    let workspace = &mut s.workspaces[w];
    let tab = workspace.tabs.remove(t);
    if workspace.tabs.is_empty() {
        s.workspaces.remove(w);
    } else if workspace.active_tab_id == tab.id {
        workspace.active_tab_id = workspace.tabs[0].id;
    }
    tab.panes.into_iter().map(|p| p.id).collect()
}
fn first_pane(node: &Layout) -> Uuid {
    match node {
        Layout::Pane { pane_id } => *pane_id,
        Layout::Split { first, .. } => first_pane(first),
    }
}
fn remove_leaf(node: Layout, target: Uuid) -> Option<Layout> {
    match node {
        Layout::Pane { pane_id } => (pane_id != target).then_some(Layout::Pane { pane_id }),
        Layout::Split {
            id,
            direction,
            ratio,
            first,
            second,
        } => match (remove_leaf(*first, target), remove_leaf(*second, target)) {
            (Some(first), Some(second)) => Some(Layout::Split {
                id,
                direction,
                ratio,
                first: Box::new(first),
                second: Box::new(second),
            }),
            (sibling, None) | (None, sibling) => sibling,
        },
    }
}
fn remove_tab_pane(tab: &mut Tab, pane_id: Uuid, index: usize) {
    tab.layout = remove_leaf(tab.layout.clone(), pane_id).expect("remaining leaf");
    tab.panes.remove(index);
    let anchor = first_pane(&tab.layout);
    tab.views.retain_mut(|view| {
        if view.pane_id != pane_id {
            return true;
        }
        match view.target {
            ViewTarget::Pane => false,
            ViewTarget::Tab => {
                view.pane_id = anchor;
                true
            }
        }
    });
}
fn split_leaf(
    node: &mut Layout,
    target: Uuid,
    added: Uuid,
    split_id: Uuid,
    direction: Direction,
    ratio: f64,
) -> bool {
    let clamped = if ratio.is_finite() {
        ratio.clamp(0.1, 0.9)
    } else {
        0.5
    };
    match node {
        Layout::Pane { pane_id } if *pane_id == target => {
            *node = Layout::Split {
                id: split_id,
                direction,
                ratio: clamped,
                first: Box::new(Layout::Pane { pane_id: target }),
                second: Box::new(Layout::Pane { pane_id: added }),
            };
            true
        }
        Layout::Split { first, second, .. } => {
            split_leaf(first, target, added, split_id, direction, clamped)
                || split_leaf(second, target, added, split_id, direction, clamped)
        }
        _ => false,
    }
}
fn resize(node: &mut Layout, target: Uuid, value: f64) -> bool {
    let clamped = if value.is_finite() {
        value.clamp(0.1, 0.9)
    } else {
        0.5
    };
    match node {
        Layout::Split {
            id,
            ratio,
            first,
            second,
            ..
        } => {
            if *id == target {
                *ratio = clamped;
                true
            } else {
                resize(first, target, clamped) || resize(second, target, clamped)
            }
        }
        _ => false,
    }
}
fn close_workspaces(s: &mut Snapshot, ids: &[Uuid], removed: &mut Vec<Uuid>) -> EditResult<()> {
    let selected: BTreeSet<_> = ids.iter().copied().collect();
    if ids.is_empty() || selected.len() != ids.len() || selected.contains(&Uuid::nil()) {
        return Err(EditError::InvalidInput);
    }
    if selected
        .iter()
        .any(|id| !s.workspaces.iter().any(|workspace| workspace.id == *id))
    {
        return Err(EditError::NotFound);
    }
    s.workspaces.retain(|workspace| {
        if selected.contains(&workspace.id) {
            removed.extend(
                workspace
                    .tabs
                    .iter()
                    .flat_map(|tab| tab.panes.iter().map(|pane| pane.id)),
            );
            false
        } else {
            true
        }
    });
    repair_focus(s);
    Ok(())
}
impl SessionDocument {
    pub fn plan(&self, edit: Edit, saved_ms: u64) -> EditResult<Change> {
        let mut s = self.snapshot().clone();
        s.saved_ms = saved_ms;
        let mut ungrouped_before = self.ungrouped_before_group_id();
        let mut added = vec![];
        let mut removed = vec![];
        let mut outcome = EditOutcome::Updated { updated: true };
        match edit {
            Edit::WorkspaceOrganization(edit) => {
                let updated = edit.apply(&mut s, &mut ungrouped_before)?;
                outcome = EditOutcome::Updated { updated };
            }
            Edit::AddWorkspace { cwd, shell } => {
                let mut workspace = Workspace::single(cwd, shell)?;
                if workspace.label.is_empty() {
                    workspace.label = default_workspace_label(&workspace.cwd);
                }
                if workspace.tabs[0].label.is_empty() {
                    workspace.tabs[0].label = "1".to_owned();
                }
                let tab = &workspace.tabs[0];
                let pane_id = tab.focused_pane_id;
                outcome = EditOutcome::Workspace {
                    workspace_id: workspace.id,
                    tab_id: tab.id,
                    pane_id,
                };
                added.push(tab.panes[0].clone());
                s.workspaces.push(workspace);
                let w = s.workspaces.len() - 1;
                set_focus(&mut s, w, 0, pane_id);
            }
            Edit::RenameWorkspace {
                workspace_id,
                label,
            } => {
                let workspace = s
                    .workspaces
                    .iter_mut()
                    .find(|w| w.id == workspace_id)
                    .ok_or(EditError::NotFound)?;
                workspace.label = label;
            }
            Edit::CloseWorkspace { workspace_id } => {
                close_workspaces(&mut s, &[workspace_id], &mut removed)?;
                outcome = EditOutcome::Closed { closed: true };
            }
            Edit::CloseWorkspaces { workspace_ids } => {
                close_workspaces(&mut s, &workspace_ids, &mut removed)?;
                outcome = EditOutcome::Closed { closed: true };
            }
            Edit::AddTab {
                workspace_id,
                cwd,
                shell,
            } => {
                let w = s
                    .workspaces
                    .iter()
                    .position(|w| w.id == workspace_id)
                    .ok_or(EditError::NotFound)?;
                let mut single = Workspace::single(cwd, shell)?;
                let mut tab = single.tabs.remove(0);
                if tab.label.is_empty() {
                    tab.label = (s.workspaces[w].tabs.len() + 1).to_string();
                }
                let pane_id = tab.focused_pane_id;
                outcome = EditOutcome::Tab {
                    tab_id: tab.id,
                    pane_id,
                };
                added.push(tab.panes[0].clone());
                s.workspaces[w].tabs.push(tab);
                let t = s.workspaces[w].tabs.len() - 1;
                set_focus(&mut s, w, t, pane_id);
            }
            Edit::SplitPane {
                pane_id,
                direction,
                ratio,
                cwd,
                shell,
            } => {
                let (w, t, _) = pane_at(&s, pane_id)?;
                let pane = Pane {
                    id: new_id()?,
                    label: None,
                    content: PaneContent::Terminal { cwd, shell },
                };
                let split_id = new_id()?;
                let tab = &mut s.workspaces[w].tabs[t];
                assert!(split_leaf(
                    &mut tab.layout,
                    pane_id,
                    pane.id,
                    split_id,
                    direction,
                    ratio
                ));
                tab.zoomed_pane_id = None;
                tab.panes.push(pane.clone());
                set_focus(&mut s, w, t, pane.id);
                outcome = EditOutcome::Split {
                    pane_id: pane.id,
                    split_id,
                };
                added.push(pane);
            }
            Edit::SplitCommandPane {
                pane_id,
                cwd,
                shell,
            } => {
                let (w, t, _) = pane_at(&s, pane_id)?;
                let pane = Pane {
                    id: new_id()?,
                    label: None,
                    content: PaneContent::Terminal { cwd, shell },
                };
                let split_id = new_id()?;
                let tab = &mut s.workspaces[w].tabs[t];
                assert!(split_leaf(
                    &mut tab.layout,
                    pane_id,
                    pane.id,
                    split_id,
                    Direction::Right,
                    0.5
                ));
                tab.panes.push(pane.clone());
                set_focus(&mut s, w, t, pane.id);
                s.workspaces[w].tabs[t].zoomed_pane_id = Some(pane.id);
                outcome = EditOutcome::Split {
                    pane_id: pane.id,
                    split_id,
                };
                added.push(pane);
            }
            Edit::CloseCommandPane {
                pane_id,
                origin,
                previous_zoom,
            } => {
                let (w, t, p) = pane_at(&s, pane_id)?;
                let tab = &mut s.workspaces[w].tabs[t];
                if tab.panes.len() < 2
                    || !tab
                        .panes
                        .iter()
                        .any(|pane| pane.id == origin && pane.id != pane_id)
                {
                    return Err(EditError::Conflict);
                }
                let focused = tab.focused_pane_id == pane_id;
                let restore_zoom = tab.zoomed_pane_id == Some(pane_id);
                remove_tab_pane(tab, pane_id, p);
                if focused {
                    tab.focused_pane_id = origin;
                }
                let zoom = if restore_zoom {
                    previous_zoom.filter(|id| tab.panes.iter().any(|pane| pane.id == *id))
                } else {
                    tab.zoomed_pane_id
                };
                let global_command = s
                    .focus
                    .as_ref()
                    .is_some_and(|focus| focus.pane_id == pane_id);
                if global_command {
                    set_focus(&mut s, w, t, origin);
                }
                s.workspaces[w].tabs[t].zoomed_pane_id = zoom;
                repair_focus(&mut s);
                removed.push(pane_id);
                outcome = EditOutcome::Closed { closed: true };
            }
            Edit::ClosePane { pane_id } => {
                let (w, t, p) = pane_at(&s, pane_id)?;
                let tab = &s.workspaces[w].tabs[t];
                let last_app_worker = tab.app_perspective.is_some()
                    && tab.panes[p].content.terminal().is_some()
                    && tab
                        .panes
                        .iter()
                        .filter(|p| p.content.terminal().is_some())
                        .count()
                        == 1;
                if tab.panes.len() == 1 || last_app_worker {
                    removed = remove_tab(&mut s, w, t);
                } else {
                    let tab = &mut s.workspaces[w].tabs[t];
                    remove_tab_pane(tab, pane_id, p);
                    if tab.focused_pane_id == pane_id {
                        tab.focused_pane_id = first_pane(&tab.layout);
                    }
                    tab.zoomed_pane_id = None;
                    removed.push(pane_id);
                }
                repair_focus(&mut s);
                outcome = EditOutcome::Closed { closed: true };
            }
            Edit::CloseTab {
                tab_id,
                expected_pane_ids,
            } => {
                let (w, t) = tab_at(&s, tab_id)?;
                if let Some(expected) = expected_pane_ids {
                    if expected.len() > MAX_ENTITIES {
                        return Err(EditError::Limit);
                    }
                    let set: BTreeSet<_> = expected.iter().copied().collect();
                    if set.len() != expected.len() || set.contains(&Uuid::nil()) {
                        return Err(EditError::InvalidInput);
                    }
                    let actual: BTreeSet<_> =
                        s.workspaces[w].tabs[t].panes.iter().map(|p| p.id).collect();
                    if set != actual {
                        return Err(EditError::Conflict);
                    }
                }
                removed = remove_tab(&mut s, w, t);
                repair_focus(&mut s);
                outcome = EditOutcome::Closed { closed: true };
            }
            Edit::FocusPane { pane_id } => {
                let (w, t, _) = pane_at(&s, pane_id)?;
                set_focus(&mut s, w, t, pane_id);
            }
            Edit::RenameTab { tab_id, label } => {
                let (w, t) = tab_at(&s, tab_id)?;
                s.workspaces[w].tabs[t].label = label;
            }
            Edit::RenamePane { pane_id, label } => {
                let (w, t, p) = pane_at(&s, pane_id)?;
                s.workspaces[w].tabs[t].panes[p].label = label;
            }
            Edit::MoveTab { tab_id, before_id } => {
                let (w, t) = tab_at(&s, tab_id)?;
                if before_id == Some(tab_id) {
                    return Err(EditError::InvalidInput);
                }
                let tabs = &mut s.workspaces[w].tabs;
                if let Some(anchor) = before_id
                    && !tabs.iter().any(|tab| tab.id == anchor)
                {
                    return Err(EditError::NotFound);
                }
                let tab = tabs.remove(t);
                let before = before_id
                    .and_then(|id| tabs.iter().position(|t| t.id == id))
                    .unwrap_or(tabs.len());
                tabs.insert(before, tab);
            }
            Edit::ResizeSplit { split_id, ratio } => {
                if !s.workspaces.iter_mut().any(|w| {
                    w.tabs
                        .iter_mut()
                        .any(|t| resize(&mut t.layout, split_id, ratio))
                }) {
                    return Err(EditError::NotFound);
                }
            }
            Edit::SwapPanes { source, target } | Edit::ReplacePane { source, target }
                if source == target =>
            {
                return Err(EditError::InvalidInput);
            }
            Edit::MovePaneToEdge { source, target, .. } if source == target => {
                return Err(EditError::InvalidInput);
            }
            Edit::SwapPanes { source, target } => {
                let (w, t, _) = pane_at(&s, source)?;
                let (tw, tt, _) = pane_at(&s, target)?;
                if (w, t) != (tw, tt) {
                    return Err(EditError::InvalidInput);
                }
                swap_leaves(&mut s.workspaces[w].tabs[t].layout, source, target);
                set_focus(&mut s, w, t, source);
                s.workspaces[w].tabs[t].zoomed_pane_id = None;
            }
            Edit::MovePaneToEdge {
                source,
                target,
                split_id,
                edge,
            } => {
                let (w, t, _) = pane_at(&s, source)?;
                let (tw, tt, _) = pane_at(&s, target)?;
                if (w, t) != (tw, tt) || contains_entity(&s, split_id) {
                    return Err(EditError::InvalidInput);
                }
                let tab = &mut s.workspaces[w].tabs[t];
                tab.layout = remove_leaf(tab.layout.clone(), source).expect("target remains");
                assert!(insert_edge(&mut tab.layout, target, source, split_id, edge));
                set_focus(&mut s, w, t, source);
                s.workspaces[w].tabs[t].zoomed_pane_id = None;
            }
            Edit::MoveTerminalPane {
                source,
                workspace_id,
                tab_id,
                reserved_id,
            } => {
                if contains_entity(&s, reserved_id) {
                    return Err(EditError::InvalidInput);
                }
                let (sw, st, sp) = pane_at(&s, source)?;
                if s.workspaces[sw].tabs[st].panes[sp]
                    .content
                    .terminal()
                    .is_none()
                {
                    return Err(EditError::InvalidInput);
                }
                let dw = s
                    .workspaces
                    .iter()
                    .position(|w| w.id == workspace_id)
                    .ok_or(EditError::NotFound)?;
                if let Some(id) = tab_id {
                    let (tw, tt) = tab_at(&s, id)?;
                    if tw != dw || (sw, st) == (tw, tt) {
                        return Err(EditError::InvalidInput);
                    }
                }
                let source_tab_id = s.workspaces[sw].tabs[st].id;
                let pane = s.workspaces[sw].tabs[st].panes[sp].clone();
                // Create the destination first so the same workspace survives an empty source.
                let destination_id = if let Some(id) = tab_id {
                    let (w, t) = tab_at(&s, id)?;
                    let tab = &mut s.workspaces[w].tabs[t];
                    let anchor = tab.focused_pane_id;
                    assert!(split_leaf(
                        &mut tab.layout,
                        anchor,
                        source,
                        reserved_id,
                        Direction::Right,
                        0.5
                    ));
                    tab.panes.push(pane);
                    tab.zoomed_pane_id = None;
                    id
                } else {
                    s.workspaces[dw].tabs.push(Tab {
                        id: reserved_id,
                        label: String::new(),
                        focused_pane_id: source,
                        zoomed_pane_id: None,
                        layout: Layout::Pane { pane_id: source },
                        panes: vec![pane],
                        views: vec![],
                        app_perspective: None,
                    });
                    reserved_id
                };
                let (w, t) = tab_at(&s, source_tab_id)?;
                if s.workspaces[w].tabs[t].panes.len() == 1 {
                    remove_tab(&mut s, w, t);
                } else {
                    let tab = &mut s.workspaces[w].tabs[t];
                    remove_tab_pane(tab, source, sp);
                    if tab.focused_pane_id == source {
                        tab.focused_pane_id = first_pane(&tab.layout);
                    }
                    tab.zoomed_pane_id = None;
                }
                let (w, t) = tab_at(&s, destination_id)?;
                set_focus(&mut s, w, t, source);
            }
            Edit::ReplacePane { source, target } => {
                let (w, t, _) = pane_at(&s, source)?;
                let (tw, tt, p) = pane_at(&s, target)?;
                if (w, t) != (tw, tt) {
                    return Err(EditError::InvalidInput);
                }
                let tab = &mut s.workspaces[w].tabs[t];
                swap_leaves(&mut tab.layout, source, target);
                remove_tab_pane(tab, target, p);
                tab.zoomed_pane_id = None;
                removed.push(target);
                set_focus(&mut s, w, t, source);
            }
            Edit::ZoomPane { pane_id, enabled } => {
                let (w, t, _) = pane_at(&s, pane_id)?;
                if enabled {
                    set_focus(&mut s, w, t, pane_id);
                    s.workspaces[w].tabs[t].zoomed_pane_id = Some(pane_id);
                } else if s.workspaces[w].tabs[t].zoomed_pane_id == Some(pane_id) {
                    s.workspaces[w].tabs[t].zoomed_pane_id = None;
                }
            }
        }
        // Topology may remove or move the original app. Never silently retarget
        // the persisted perspective to another application.
        for workspace in &mut s.workspaces {
            for tab in &mut workspace.tabs {
                if tab.app_perspective.is_some()
                    && tab
                        .panes
                        .iter()
                        .filter(|p| matches!(p.content, PaneContent::App { .. }))
                        .count()
                        != 1
                {
                    tab.app_perspective = None;
                }
            }
        }
        let mut document = SessionDocument::new(s)?;
        document.set_desktop_bindings(self.desktop_bindings().to_vec())?;
        document.set_ungrouped_before_group_id(ungrouped_before)?;
        Ok(Change {
            document,
            added,
            removed,
            outcome,
        })
    }
}
