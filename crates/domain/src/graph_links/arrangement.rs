use super::{Document, Error, MAX_REVISION, Result, positions::Position};
use crate::graph_layout::{FrameId, Positions, Rect, Top, frames};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

#[derive(Serialize)]
pub struct Arrangement<'a> {
    revision: u64,
    positions: Vec<&'a Position>,
    frames: Vec<WorkspaceFrame>,
    worktree_frames: Vec<WorktreeFrame<'a>>,
    unplaced: Vec<Uuid>,
}

#[derive(Serialize)]
struct WorkspaceFrame {
    workspace_id: Uuid,
    #[serde(flatten)]
    rect: Rect,
}

#[derive(Serialize)]
struct WorktreeFrame<'a> {
    key: &'a str,
    workspace_ids: Vec<Uuid>,
    #[serde(flatten)]
    rect: Rect,
}

fn pane_ids(topology: &[Top]) -> BTreeSet<Uuid> {
    topology
        .iter()
        .flat_map(Top::members)
        .flat_map(|member| member.panes.iter().copied())
        .collect()
}

impl Document {
    fn all_positions(&self) -> impl Iterator<Item = &Position> {
        self.positions.iter().chain(&self.automatic_positions)
    }

    /// Capture just the positions needed by the pure layout calculation.
    /// A fully placed current structure has no work to run.
    pub fn arrangement_input(&self, topology: &[Top]) -> Option<Positions> {
        let ids = pane_ids(topology);
        if ids.len() == self.positions.len() + self.automatic_positions.len()
            && self
                .all_positions()
                .all(|position| ids.contains(&position.pane_id))
        {
            return None;
        }
        Some(self.points_in(&ids))
    }

    pub(super) fn arrangement_points(&self, topology: &[Top]) -> Positions {
        self.points_in(&pane_ids(topology))
    }

    fn points_in(&self, ids: &BTreeSet<Uuid>) -> Positions {
        self.all_positions()
            .filter(|position| ids.contains(&position.pane_id))
            .map(|position| (position.pane_id, position.point()))
            .collect()
    }

    /// Prepare one replacement for the computed positions and existing rules.
    /// Retain the origin of previously placed current points and classify only new points as automatic.
    pub fn apply_arrangement(
        &self,
        topology: &[Top],
        computed: Positions,
    ) -> Result<Option<(Self, Vec<u8>)>> {
        let Some(mut next) = self.prepare_arrangement(topology, computed)? else {
            return Ok(None);
        };
        if self.revision == MAX_REVISION {
            return Err(Error::Limit);
        }
        next.revision += 1;
        let bytes = next.encode()?;
        Ok(Some((next, bytes)))
    }

    /// Prepare position changes without advancing the document's revision.
    pub(super) fn prepare_arrangement(
        &self,
        topology: &[Top],
        computed: Positions,
    ) -> Result<Option<Self>> {
        let ids = pane_ids(topology);
        if computed.keys().any(|id| !ids.contains(id))
            || self.all_positions().any(|position| {
                ids.contains(&position.pane_id) && !computed.contains_key(&position.pane_id)
            })
        {
            return Err(Error::Invalid);
        }
        let mut manual = Vec::with_capacity(self.positions.len());
        let mut automatic = Vec::with_capacity(computed.len().saturating_sub(self.positions.len()));
        for (id, point) in computed {
            let row = Position::from_point(id, point)?;
            if self
                .positions
                .binary_search_by_key(&id, |known| known.pane_id)
                .is_ok()
            {
                manual.push(row);
            } else {
                automatic.push(row);
            }
        }
        if self.positions == manual && self.automatic_positions == automatic {
            return Ok(None);
        }
        let mut next = self.clone();
        next.positions = manual;
        next.automatic_positions = automatic;
        next.validate()?;
        Ok(Some(next))
    }

    /// All current points, with frame bounds derived from the same positions.
    pub fn arrangement<'a>(&'a self, topology: &'a [Top]) -> Arrangement<'a> {
        let ids = pane_ids(topology);
        let mut positions: Vec<_> = self
            .all_positions()
            .filter(|position| ids.contains(&position.pane_id))
            .collect();
        positions.sort_unstable_by_key(|position| position.pane_id);
        let points: Positions = positions
            .iter()
            .map(|position| (position.pane_id, position.point()))
            .collect();
        let groups: BTreeMap<_, _> = topology
            .iter()
            .filter_map(|top| match top {
                Top::Worktree { key, members } => Some((key.as_str(), members.as_slice())),
                Top::Workspace(_) => None,
            })
            .collect();
        let mut workspace_frames = Vec::new();
        let mut worktree_frames = Vec::new();
        for frame in frames(topology, &points) {
            match frame.id {
                FrameId::Workspace(workspace_id) => workspace_frames.push(WorkspaceFrame {
                    workspace_id,
                    rect: frame.rect,
                }),
                FrameId::Machine(_) => unreachable!("local topology has no machine frame"),
                FrameId::Worktree(key) => worktree_frames.push(WorktreeFrame {
                    key,
                    workspace_ids: groups[key]
                        .iter()
                        .map(|member| member.workspace_id)
                        .collect(),
                    rect: frame.rect,
                }),
            }
        }
        Arrangement {
            revision: self.revision,
            positions,
            frames: workspace_frames,
            worktree_frames,
            unplaced: ids
                .into_iter()
                .filter(|id| !points.contains_key(id))
                .collect(),
        }
    }
}
