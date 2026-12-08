use super::{FrameId, Member, Placement, PlacementError, Positions, Top, place_node};
use crate::{Layout, SessionDocument};
use uuid::Uuid;

/// Use the order of workspace and tab records and the leaves of each split.
pub fn local_topology(document: &SessionDocument) -> Vec<Top> {
    local_members(document)
        .into_iter()
        .map(Top::Workspace)
        .collect()
}

pub fn local_members(document: &SessionDocument) -> Vec<Member> {
    document
        .snapshot()
        .workspaces
        .iter()
        .map(|workspace| {
            let mut panes = Vec::new();
            for tab in &workspace.tabs {
                collect_panes(&tab.layout, &mut panes);
            }
            Member {
                workspace_id: workspace.id,
                panes,
            }
        })
        .collect()
}

fn collect_panes(layout: &Layout, panes: &mut Vec<Uuid>) {
    match layout {
        Layout::Pane { pane_id } => panes.push(*pane_id),
        Layout::Split { first, second, .. } => {
            collect_panes(first, panes);
            collect_panes(second, panes);
        }
    }
}

/// Retain current positions and place missing nodes where there is room.
/// A node without a legal placement remains absent from the result.
pub fn fill_positions(topology: &[Top], existing: &Positions) -> Positions {
    fill_using(topology, existing, place_node)
}

fn fill_using<'a>(
    topology: &'a [Top],
    existing: &Positions,
    mut place: impl FnMut(&'a [Top], &Positions, Uuid) -> Result<Placement<'a>, PlacementError>,
) -> Positions {
    let members = || {
        topology
            .iter()
            .flat_map(|top| top.members().iter().map(move |member| (top, member)))
    };
    let mut positions: Positions = members()
        .flat_map(|(_, member)| &member.panes)
        .filter_map(|&pane| {
            let &point = existing.get(&pane)?;
            point.is_bounded().then_some((pane, point))
        })
        .collect();

    let mut place_current = |top: &Top, member: &Member, pane, positions: &mut Positions| {
        if let Ok(placement) = place(topology, positions, member.workspace_id) {
            apply_placement(top, member, pane, positions, placement);
        }
    };
    for (top, member) in members() {
        if !member.panes.iter().any(|pane| positions.contains_key(pane))
            && let Some(&pane) = member.panes.first()
        {
            place_current(top, member, pane, &mut positions);
        }
    }
    for (top, member) in members() {
        for &pane in &member.panes {
            if !positions.contains_key(&pane) {
                place_current(top, member, pane, &mut positions);
            }
        }
    }
    positions
}

fn apply_placement(
    top: &Top,
    member: &Member,
    pane: Uuid,
    positions: &mut Positions,
    placement: Placement<'_>,
) {
    if let Some(translation) = placement.translation {
        let moved = match translation.scope {
            FrameId::Workspace(_) => std::slice::from_ref(member),
            FrameId::Worktree(_) => top.members(),
            FrameId::Machine(_) => unreachable!("local topology has no machine frame"),
        };
        for pane in moved.iter().flat_map(|member| &member.panes) {
            if let Some(point) = positions.get_mut(pane) {
                *point = point.by(translation.offset);
            }
        }
    }
    positions.insert(pane, placement.position);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unplaced_first_node_is_tried_again_after_other_workspaces_get_their_first_point() {
        let one = Uuid::from_u128(1);
        let two = Uuid::from_u128(2);
        let first = Uuid::from_u128(11);
        let second = Uuid::from_u128(21);
        let topology = [
            Top::Workspace(Member {
                workspace_id: one,
                panes: vec![first],
            }),
            Top::Workspace(Member {
                workspace_id: two,
                panes: vec![second],
            }),
        ];
        let mut visited = Vec::new();
        let placed = fill_using(&topology, &Positions::new(), |top, positions, workspace| {
            visited.push(workspace);
            if visited.len() == 1 {
                assert!(positions.is_empty());
                return Err(PlacementError::NoSpace);
            }
            place_node(top, positions, workspace)
        });

        assert_eq!(visited, [one, two, one]);
        assert!(placed.contains_key(&first));
        assert!(placed.contains_key(&second));
    }
}
