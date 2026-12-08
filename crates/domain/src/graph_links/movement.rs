use super::positions::{Coordinate, Position};
use super::{Document, Error, MAX_OPERATIONS, MAX_REVISION, Operation, Patch};
use crate::graph_layout::{
    DropError, Positions, Top, fill_positions, graph_overlap_increases, resolve_drop,
};
use serde::Deserialize;
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MovementError {
    Settings(Error),
    FrameOverlap,
}

impl From<Error> for MovementError {
    fn from(error: Error) -> Self {
        Self::Settings(error)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveRequest {
    base_revision: u64,
    worktree_key: Option<String>,
    moves: Vec<Position>,
}

fn current_worktree(
    topology: &[Top],
    key: &str,
    panes: &HashSet<Uuid>,
    points: &Positions,
) -> bool {
    let Some(members) = topology.iter().find_map(|top| match top {
        Top::Worktree {
            key: current,
            members,
        } if current == key => Some(members),
        _ => None,
    }) else {
        return false;
    };
    let mut current = members.iter().flat_map(|member| &member.panes);
    current.clone().count() == panes.len()
        && current.all(|pane| panes.contains(pane) && points.contains_key(pane))
}

impl Patch {
    pub fn moves_nodes(&self) -> bool {
        self.operations.iter().any(|op| {
            matches!(
                op,
                Operation::MoveNode { .. }
                    | Operation::AddNode { .. }
                    | Operation::MoveRemoteNode { .. }
                    | Operation::RemoveNode { .. }
                    | Operation::RekeyNode { .. }
            )
        })
    }
}

impl Document {
    pub fn apply_with_frame_guard(
        &self,
        patch: Patch,
        terminals: &HashSet<Uuid>,
        nodes: &HashSet<Uuid>,
        topology: &[Top],
    ) -> Result<(Self, Vec<u8>), MovementError> {
        self.apply_for_graph_with_frame_guard(patch, terminals, nodes, &HashSet::new(), topology)
    }

    /// Guard local and retained remote frames with the same comparison used for local edits.
    pub fn apply_for_graph_with_frame_guard(
        &self,
        patch: Patch,
        terminals: &HashSet<Uuid>,
        nodes: &HashSet<Uuid>,
        live_remote: &HashSet<super::Endpoint>,
        topology: &[Top],
    ) -> Result<(Self, Vec<u8>), MovementError> {
        let touches_points = patch.operations.iter().any(|op| {
            matches!(
                op,
                Operation::MoveNode { .. }
                    | Operation::AddNode { .. }
                    | Operation::MoveRemoteNode { .. }
            )
        });
        let (candidate, bytes) = self.apply_for_graph(patch, terminals, nodes, live_remote)?;
        if touches_points {
            let before_remote = self
                .remote_nodes
                .iter()
                .map(|node| (node.key, node.point()))
                .collect();
            let after_remote = candidate
                .remote_nodes
                .iter()
                .map(|node| (node.key, node.point()))
                .collect();
            if !graph_overlap_increases(
                topology,
                &self.arrangement_points(topology),
                &candidate.arrangement_points(topology),
                &before_remote,
                &after_remote,
            )
            .is_empty()
            {
                return Err(MovementError::FrameOverlap);
            }
        }
        Ok((candidate, bytes))
    }

    pub fn apply_moves(
        &self,
        request: MoveRequest,
        terminals: &HashSet<Uuid>,
        nodes: &HashSet<Uuid>,
        topology: &[Top],
    ) -> Result<(Self, Vec<u8>), MovementError> {
        if self.revision != request.base_revision {
            return Err(Error::Conflict.into());
        }
        if request.moves.is_empty()
            || request.moves.len() > MAX_OPERATIONS
            || self.revision == MAX_REVISION
        {
            return Err(Error::Limit.into());
        }
        let mut seen = HashSet::with_capacity(request.moves.len());
        let mut sought = Vec::with_capacity(request.moves.len());
        for point in request.moves {
            if !seen.insert(point.pane_id) {
                return Err(Error::Invalid.into());
            }
            if !nodes.contains(&point.pane_id) {
                let error = if request.worktree_key.is_some() {
                    Error::Conflict
                } else {
                    Error::Invalid
                };
                return Err(error.into());
            }
            sought.push((point.pane_id, point.point()));
        }
        let resolve = |baseline: &Positions| {
            resolve_drop(topology, baseline, &sought).map_err(|error| match error {
                DropError::NoSpace => MovementError::FrameOverlap,
                DropError::InvalidPosition | DropError::UnknownPane => Error::Invalid.into(),
            })
        };
        let mut points = self.arrangement_points(topology);
        if let Some(key) = request.worktree_key
            && !current_worktree(topology, &key, &seen, &points)
        {
            // Git membership can change between reads without moving a point
            // or advancing the saved layout revision.
            return Err(Error::Conflict.into());
        }
        let incomplete = points.len() < nodes.len();
        if incomplete {
            points = fill_positions(topology, &points);
        }
        let mut resolved = resolve(&points)?;
        let arrangement = if incomplete {
            // A move can free room for an unplaced pane. Include that placement
            // before publishing the revision, so a read of the same topology
            // cannot immediately move the hand-placed points again.
            loop {
                points.extend(&resolved);
                if points.len() == nodes.len() {
                    break;
                }
                let filled = fill_positions(topology, &points);
                if filled.len() == points.len() {
                    break;
                }
                let translated = resolved
                    .iter()
                    .any(|(id, point)| filled.get(id) != Some(point));
                points = filled;
                if translated {
                    resolved = resolve(&points)?;
                }
                // Every continuing pass placed at least one additional pane.
            }
            self.prepare_arrangement(topology, points)?
        } else {
            None
        };
        let operations = resolved
            .into_iter()
            .map(|(pane_id, point)| {
                Ok(Operation::MoveNode {
                    pane_id,
                    x: Coordinate::try_from(point.x).map_err(|_| Error::Invalid)?,
                    y: Coordinate::try_from(point.y).map_err(|_| Error::Invalid)?,
                })
            })
            .collect::<super::Result<Vec<_>>>()?;
        let (candidate, bytes) = arrangement
            .as_ref()
            .unwrap_or(self)
            .apply_for_nodes(
                Patch {
                    base_revision: request.base_revision,
                    operations,
                },
                terminals,
                nodes,
            )
            .map_err(MovementError::from)?;
        let before_remote = self
            .remote_nodes
            .iter()
            .map(|node| (node.key, node.point()))
            .collect();
        let after_remote = candidate
            .remote_nodes
            .iter()
            .map(|node| (node.key, node.point()))
            .collect();
        if !graph_overlap_increases(
            topology,
            &self.arrangement_points(topology),
            &candidate.arrangement_points(topology),
            &before_remote,
            &after_remote,
        )
        .is_empty()
        {
            return Err(MovementError::FrameOverlap);
        }
        Ok((candidate, bytes))
    }
}
