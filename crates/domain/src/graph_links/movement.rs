use super::positions::{Coordinate, Position};
use super::{Document, Error, MAX_OPERATIONS, Operation, Patch};
use crate::graph_layout::{DropError, Positions, Top, overlap_increases, resolve_drop};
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
    moves: Vec<Position>,
}

impl Document {
    pub fn apply_with_frame_guard(
        &self,
        patch: Patch,
        terminals: &HashSet<Uuid>,
        nodes: &HashSet<Uuid>,
        topology: &[Top],
    ) -> Result<(Self, Vec<u8>), MovementError> {
        let touches_points = patch
            .operations
            .iter()
            .any(|op| matches!(op, Operation::MoveNode { .. }));
        let (candidate, bytes) = self.apply_for_nodes(patch, terminals, nodes)?;
        if touches_points
            && !overlap_increases(
                topology,
                &self.arrangement_points(topology),
                &candidate.arrangement_points(topology),
            )
            .is_empty()
        {
            return Err(MovementError::FrameOverlap);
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
        if request.moves.is_empty() || request.moves.len() > MAX_OPERATIONS {
            return Err(Error::Limit.into());
        }
        let mut sought = Positions::new();
        for point in request.moves {
            if !nodes.contains(&point.pane_id)
                || sought.insert(point.pane_id, point.point()).is_some()
            {
                return Err(Error::Invalid.into());
            }
        }
        let resolved = resolve_drop(topology, &self.arrangement_points(topology), &sought)
            .map_err(|error| match error {
                DropError::NoSpace => MovementError::FrameOverlap,
                DropError::InvalidPosition | DropError::UnknownPane => Error::Invalid.into(),
            })?;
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
        self.apply_for_nodes(
            Patch {
                base_revision: request.base_revision,
                operations,
            },
            terminals,
            nodes,
        )
        .map_err(Into::into)
    }
}
