use crate::{EditError, Group, MAX_ENTITIES, MAX_TEXT_BYTES, Snapshot};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrganizationDirection {
    Previous,
    Next,
}
#[derive(Clone, Debug)]
pub struct OrganizationDestination {
    pub group_id: Uuid,
    pub expected_label: String,
}
#[derive(Clone, Debug)]
pub enum OrganizationEdit {
    RenameWorkspace {
        workspace_id: Uuid,
        expected_label: String,
        expected_group_id: Option<Uuid>,
        label: String,
    },
    CreateGroup {
        group_id: Uuid,
        label: String,
    },
    RenameGroup {
        group_id: Uuid,
        expected_label: String,
        label: String,
    },
    SetMembership {
        workspace_id: Uuid,
        expected_group_id: Option<Uuid>,
        destination: Option<OrganizationDestination>,
    },
    DeleteGroup {
        group_id: Uuid,
        expected_label: String,
        expected_member_ids: Vec<Uuid>,
    },
    SetCollapsed {
        group_id: Uuid,
        expected_collapsed: bool,
        collapsed: bool,
    },
    MoveWorkspace {
        workspace_id: Uuid,
        expected_group_id: Option<Uuid>,
        direction: OrganizationDirection,
        expected_neighbor_id: Option<Uuid>,
    },
    MoveGroup {
        group_id: Uuid,
        direction: OrganizationDirection,
        expected_neighbor_id: Option<Uuid>,
    },
}
fn label_valid(s: &str) -> bool {
    s.len() <= MAX_TEXT_BYTES && !s.contains('\0')
}
fn neighbor<T>(items: &[T], index: usize, direction: OrganizationDirection) -> Option<usize> {
    match direction {
        OrganizationDirection::Previous => index.checked_sub(1),
        OrganizationDirection::Next => (index + 1 < items.len()).then_some(index + 1),
    }
}
impl OrganizationEdit {
    pub(crate) fn apply(self, s: &mut Snapshot) -> Result<bool, EditError> {
        use OrganizationEdit::*;
        let valid = |label: &str| {
            if label_valid(label) {
                Ok(())
            } else {
                Err(EditError::InvalidInput)
            }
        };
        match self {
            RenameWorkspace {
                workspace_id,
                expected_label,
                expected_group_id,
                label,
            } => {
                valid(&expected_label)?;
                valid(&label)?;
                let w = s
                    .workspaces
                    .iter_mut()
                    .find(|w| w.id == workspace_id)
                    .ok_or(EditError::Conflict)?;
                if w.label != expected_label || w.group_id != expected_group_id {
                    return Err(EditError::Conflict);
                }
                let changed = w.label != label;
                w.label = label;
                Ok(changed)
            }
            CreateGroup { group_id, label } => {
                valid(&label)?;
                if group_id.get_version_num() != 4
                    || group_id.get_variant() != uuid::Variant::RFC4122
                {
                    return Err(EditError::InvalidInput);
                }
                // The ordinary snapshot validator checks global entity uniqueness, including split IDs.
                let mut candidate = s.clone();
                candidate.groups.push(Group {
                    id: group_id,
                    label: label.clone(),
                    collapsed: false,
                });
                match crate::validate::snapshot(&candidate) {
                    Ok(()) => (),
                    Err(crate::Error::LimitExceeded) => return Err(EditError::Limit),
                    Err(_) => return Err(EditError::Conflict),
                }
                s.groups.push(Group {
                    id: group_id,
                    label,
                    collapsed: false,
                });
                Ok(true)
            }
            RenameGroup {
                group_id,
                expected_label,
                label,
            } => {
                valid(&expected_label)?;
                valid(&label)?;
                let g = s
                    .groups
                    .iter_mut()
                    .find(|g| g.id == group_id)
                    .ok_or(EditError::Conflict)?;
                if g.label != expected_label {
                    return Err(EditError::Conflict);
                }
                let changed = g.label != label;
                g.label = label;
                Ok(changed)
            }
            SetMembership {
                workspace_id,
                expected_group_id,
                destination,
            } => {
                if let Some(d) = &destination {
                    valid(&d.expected_label)?;
                    if !s
                        .groups
                        .iter()
                        .any(|g| g.id == d.group_id && g.label == d.expected_label)
                    {
                        return Err(EditError::Conflict);
                    }
                }
                let i = s
                    .workspaces
                    .iter()
                    .position(|w| w.id == workspace_id)
                    .ok_or(EditError::Conflict)?;
                if s.workspaces[i].group_id != expected_group_id {
                    return Err(EditError::Conflict);
                }
                let target = destination.map(|d| d.group_id);
                if target == expected_group_id {
                    return Ok(false);
                }
                let mut w = s.workspaces.remove(i);
                w.group_id = target;
                let end = s
                    .workspaces
                    .iter()
                    .rposition(|w| w.group_id == target)
                    .map_or(s.workspaces.len(), |i| i + 1);
                s.workspaces.insert(end, w);
                Ok(true)
            }
            DeleteGroup {
                group_id,
                expected_label,
                expected_member_ids,
            } => {
                valid(&expected_label)?;
                if expected_member_ids.len() > MAX_ENTITIES
                    || expected_member_ids.iter().any(Uuid::is_nil)
                    || expected_member_ids.iter().collect::<HashSet<_>>().len()
                        != expected_member_ids.len()
                {
                    return Err(EditError::InvalidInput);
                }
                let i = s
                    .groups
                    .iter()
                    .position(|g| g.id == group_id && g.label == expected_label)
                    .ok_or(EditError::Conflict)?;
                let actual: Vec<_> = s
                    .workspaces
                    .iter()
                    .filter(|w| w.group_id == Some(group_id))
                    .map(|w| w.id)
                    .collect();
                if actual != expected_member_ids {
                    return Err(EditError::Conflict);
                }
                let mut moved = Vec::new();
                s.workspaces.retain(|w| {
                    if w.group_id == Some(group_id) {
                        let mut w = w.clone();
                        w.group_id = None;
                        moved.push(w);
                        false
                    } else {
                        true
                    }
                });
                let end = s
                    .workspaces
                    .iter()
                    .rposition(|w| w.group_id.is_none())
                    .map_or(s.workspaces.len(), |i| i + 1);
                s.workspaces.splice(end..end, moved);
                s.groups.remove(i);
                Ok(true)
            }
            SetCollapsed {
                group_id,
                expected_collapsed,
                collapsed,
            } => {
                let g = s
                    .groups
                    .iter_mut()
                    .find(|g| g.id == group_id)
                    .ok_or(EditError::Conflict)?;
                if g.collapsed != expected_collapsed {
                    return Err(EditError::Conflict);
                }
                let changed = g.collapsed != collapsed;
                g.collapsed = collapsed;
                Ok(changed)
            }
            MoveWorkspace {
                workspace_id,
                expected_group_id,
                direction,
                expected_neighbor_id,
            } => {
                let positions: Vec<_> = s
                    .workspaces
                    .iter()
                    .enumerate()
                    .filter(|(_, w)| w.group_id == expected_group_id)
                    .map(|(i, _)| i)
                    .collect();
                let i = positions
                    .iter()
                    .position(|&i| s.workspaces[i].id == workspace_id)
                    .ok_or(EditError::Conflict)?;
                let other = neighbor(&positions, i, direction).map(|n| positions[n]);
                if other.map(|n| s.workspaces[n].id) != expected_neighbor_id {
                    return Err(EditError::Conflict);
                }
                if let Some(n) = other {
                    s.workspaces.swap(positions[i], n);
                    Ok(true)
                } else {
                    Ok(false)
                }
            }
            MoveGroup {
                group_id,
                direction,
                expected_neighbor_id,
            } => {
                let i = s
                    .groups
                    .iter()
                    .position(|g| g.id == group_id)
                    .ok_or(EditError::Conflict)?;
                let other = neighbor(&s.groups, i, direction);
                if other.map(|n| s.groups[n].id) != expected_neighbor_id {
                    return Err(EditError::Conflict);
                }
                if let Some(n) = other {
                    s.groups.swap(i, n);
                    Ok(true)
                } else {
                    Ok(false)
                }
            }
        }
    }
}
