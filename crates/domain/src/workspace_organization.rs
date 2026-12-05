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
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrganizationItem {
    Workspace(Uuid),
    Group(Uuid),
    Ungrouped,
}
#[derive(Clone, Debug)]
pub struct OrganizationProjectedItem {
    pub workspace_id: Uuid,
    pub members: Vec<Uuid>,
}
#[derive(Clone, Debug)]
pub struct OrganizationContainer {
    pub group_id: Option<Uuid>,
    pub items: Vec<Uuid>,
}
#[derive(Clone, Debug)]
pub struct OrganizationProjection {
    pub items: Vec<OrganizationProjectedItem>,
    pub containers: Vec<OrganizationContainer>,
}
#[derive(Clone, Debug)]
pub enum OrganizationEdit {
    CreateGroupForItem {
        group_id: Uuid,
        label: String,
        workspace_id: Uuid,
        projection: OrganizationProjection,
    },
    SetItemMembership {
        workspace_id: Uuid,
        destination: Option<OrganizationDestination>,
        projection: OrganizationProjection,
    },
    MoveItemBefore {
        item: OrganizationItem,
        before: Option<OrganizationItem>,
        projection: OrganizationProjection,
    },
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
    pub(crate) fn apply(
        self,
        s: &mut Snapshot,
        ungrouped_before: &mut Option<Uuid>,
    ) -> Result<bool, EditError> {
        use OrganizationEdit::*;
        let valid = |label: &str| {
            if label_valid(label) {
                Ok(())
            } else {
                Err(EditError::InvalidInput)
            }
        };
        match self {
            CreateGroupForItem {
                group_id,
                label,
                workspace_id,
                projection,
            } => {
                let members = projected_members(&projection, workspace_id)?;
                OrganizationEdit::CreateGroup { group_id, label }.apply(s, ungrouped_before)?;
                move_members(s, &members, Some(group_id))?;
                Ok(true)
            }
            SetItemMembership {
                workspace_id,
                destination,
                projection,
            } => {
                let members = projected_members(&projection, workspace_id)?;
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
                move_members(s, &members, destination.map(|d| d.group_id))
            }
            MoveItemBefore {
                item,
                before,
                projection,
            } => {
                if before.as_ref() == Some(&item) {
                    return Err(EditError::InvalidInput);
                }
                match item {
                    OrganizationItem::Workspace(id) => {
                        let id = projection
                            .items
                            .iter()
                            .find(|item| item.members.contains(&id))
                            .map(|item| item.workspace_id)
                            .ok_or(EditError::Conflict)?;
                        let container = projection
                            .containers
                            .iter()
                            .find(|c| c.items.contains(&id))
                            .ok_or(EditError::Conflict)?;
                        let before_id = match before {
                            None => None,
                            Some(OrganizationItem::Workspace(id)) => Some(
                                projection
                                    .items
                                    .iter()
                                    .find(|item| item.members.contains(&id))
                                    .map(|item| item.workspace_id)
                                    .ok_or(EditError::Conflict)?,
                            ),
                            _ => return Err(EditError::InvalidInput),
                        };
                        if before_id == Some(id) {
                            return Err(EditError::InvalidInput);
                        }
                        let mut order = container.items.clone();
                        let from = order
                            .iter()
                            .position(|x| *x == id)
                            .ok_or(EditError::Conflict)?;
                        order.remove(from);
                        let to = match before_id {
                            Some(id) => order
                                .iter()
                                .position(|x| *x == id)
                                .ok_or(EditError::Conflict)?,
                            None => order.len(),
                        };
                        order.insert(to, id);
                        if order == container.items {
                            return Ok(false);
                        }
                        let ids: HashSet<Uuid> = container
                            .items
                            .iter()
                            .flat_map(|id| projected_members(&projection, *id).unwrap_or_default())
                            .collect();
                        let positions: Vec<usize> = s
                            .workspaces
                            .iter()
                            .enumerate()
                            .filter(|(_, w)| {
                                w.group_id == container.group_id && ids.contains(&w.id)
                            })
                            .map(|(i, _)| i)
                            .collect();
                        let mut ordered = Vec::new();
                        for id in order {
                            let members = projected_members(&projection, id)?;
                            ordered.extend(
                                s.workspaces
                                    .iter()
                                    .filter(|w| {
                                        w.group_id == container.group_id && members.contains(&w.id)
                                    })
                                    .cloned(),
                            );
                        }
                        if ordered.len() != positions.len() {
                            return Err(EditError::Conflict);
                        }
                        for (position, workspace) in positions.into_iter().zip(ordered) {
                            s.workspaces[position] = workspace;
                        }
                        Ok(true)
                    }
                    top => {
                        let mut order: Vec<OrganizationItem> = s
                            .groups
                            .iter()
                            .map(|g| OrganizationItem::Group(g.id))
                            .collect();
                        let position = ungrouped_before
                            .and_then(|id| s.groups.iter().position(|g| g.id == id))
                            .unwrap_or(order.len());
                        order.insert(position, OrganizationItem::Ungrouped);
                        let original = order.clone();
                        let from = order
                            .iter()
                            .position(|x| *x == top)
                            .ok_or(EditError::Conflict)?;
                        order.remove(from);
                        let to = match before {
                            Some(OrganizationItem::Workspace(_)) => {
                                return Err(EditError::InvalidInput);
                            }
                            Some(ref item) => order
                                .iter()
                                .position(|x| x == item)
                                .ok_or(EditError::Conflict)?,
                            None => order.len(),
                        };
                        order.insert(to, top);
                        if order == original {
                            return Ok(false);
                        }
                        let mut groups = Vec::new();
                        for item in &order {
                            if let OrganizationItem::Group(id) = item {
                                groups.push(
                                    s.groups
                                        .iter()
                                        .find(|g| g.id == *id)
                                        .ok_or(EditError::Conflict)?
                                        .clone(),
                                );
                            }
                        }
                        let ungrouped = order
                            .iter()
                            .position(|item| *item == OrganizationItem::Ungrouped)
                            .ok_or(EditError::Conflict)?;
                        *ungrouped_before = groups.get(ungrouped).map(|g| g.id);
                        s.groups = groups;
                        Ok(true)
                    }
                }
            }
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
                let index = ungrouped_before
                    .and_then(|id| s.groups.iter().position(|g| g.id == id))
                    .unwrap_or(s.groups.len());
                s.groups.insert(
                    index,
                    Group {
                        id: group_id,
                        label,
                        collapsed: false,
                    },
                );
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
                if *ungrouped_before == Some(group_id) {
                    *ungrouped_before = s.groups.get(i + 1).map(|g| g.id);
                }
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
                    let position =
                        ungrouped_before.and_then(|id| s.groups.iter().position(|g| g.id == id));
                    s.groups.swap(i, n);
                    if let Some(position) = position {
                        *ungrouped_before = Some(s.groups[position].id);
                    }
                    Ok(true)
                } else {
                    Ok(false)
                }
            }
        }
    }
}

fn projected_members(
    projection: &OrganizationProjection,
    id: Uuid,
) -> Result<Vec<Uuid>, EditError> {
    projection
        .items
        .iter()
        .find(|item| item.members.contains(&id))
        .map(|item| item.members.clone())
        .ok_or(EditError::Conflict)
}
fn move_members(
    s: &mut Snapshot,
    members: &[Uuid],
    destination: Option<Uuid>,
) -> Result<bool, EditError> {
    if members.is_empty() || members.iter().collect::<HashSet<_>>().len() != members.len() {
        return Err(EditError::Conflict);
    }
    if members
        .iter()
        .any(|id| !s.workspaces.iter().any(|w| w.id == *id))
    {
        return Err(EditError::Conflict);
    }
    if members.iter().all(|id| {
        s.workspaces
            .iter()
            .any(|w| w.id == *id && w.group_id == destination)
    }) {
        let group: Vec<_> = s
            .workspaces
            .iter()
            .filter(|w| w.group_id == destination)
            .map(|w| w.id)
            .collect();
        if group.len() >= members.len()
            && group[group.len() - members.len()..]
                .iter()
                .all(|id| members.contains(id))
        {
            return Ok(false);
        }
    }
    let original = s.workspaces.clone();
    let mut moved = Vec::new();
    s.workspaces.retain(|w| {
        if members.contains(&w.id) {
            let mut w = w.clone();
            w.group_id = destination;
            moved.push(w);
            false
        } else {
            true
        }
    });
    let end = s
        .workspaces
        .iter()
        .rposition(|w| w.group_id == destination)
        .map_or(s.workspaces.len(), |i| i + 1);
    s.workspaces.splice(end..end, moved);
    Ok(s.workspaces != original)
}
